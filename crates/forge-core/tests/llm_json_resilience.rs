use serde::Deserialize;
use tempfile::TempDir;

use forge_core::db::Database;
use forge_core::llm::tolerant::{
    FlexibleBullet, FlexibleSkills, deserialize_flexible_bool, deserialize_flexible_u32,
    deserialize_string_or_vec, sanitize_llm_json,
};
use forge_core::llm::{
    CompletionRequest, LlmErrorDiagnostic, MockLlmProvider, ModelSplit,
    complete_json_with_diagnostics,
};
use forge_core::pipeline::{
    GenerationRequest, ResumeReviewResult, run_auto_generate, run_qa_gap_analysis,
    run_resume_review,
};
use forge_core::render::compile_sample_resume_pdf;
use forge_core::scoring::MatchScore;
use forge_core::settings::PdfRenderOptions;
use forge_core::vault::ai_import::{
    VaultClarificationAnswer, VaultExtractionResponse, extract_vault_with_llm_and_log,
    finalize_vault_with_llm_and_log,
};
use forge_core::vault::import::extract_pdf_text;
use forge_core::vault::{AppPaths, VaultStore, assign_canonical_ids, sample_master_resume};
use forge_core::verify::entity_lock::TailoredResumeDraft;
use forge_core::verify::voice::VoiceConfig;

#[tokio::test]
async fn test_01_replay_vault_ingestion_crash_string_bullets_and_null_urls() {
    let raw_llm = serde_json::json!({
        "master_resume": {
            "basics": {
                "name": "Alex Morgan",
                "email": "alex.morgan@example.com",
                "github": null,
                "website": null
            },
            "experience": [{
                "company": "Contoso Cloud",
                "title": "Systems Administrator",
                "start_date": "Mar 2023",
                "end_date": "Present",
                "is_current": true,
                "bullets": [
                    "Resolved Active Directory authentication wait times across 1,400 endpoints.",
                    "Automated PowerShell onboarding scripts cutting provisioning time by 45%."
                ]
            }],
            "education": [],
            "certifications": [],
            "skills": []
        },
        "user_bio_markdown": "# Bio\nPractical systems administrator."
    });

    let mock = MockLlmProvider::with_responses(vec![raw_llm.to_string()]);
    let draft = extract_vault_with_llm_and_log(&mock, "mock-model", "resume text", None, None, None)
        .await
        .expect("string bullets + null urls should parse cleanly");

    assert_eq!(draft.master_resume.basics.github, None);
    assert_eq!(draft.master_resume.basics.website, None);
    assert_eq!(draft.master_resume.experience[0].id, "exp_01");
    assert_eq!(draft.master_resume.experience[0].bullets[0].id, "exp_01_b1");
    assert_eq!(draft.master_resume.experience[0].bullets[1].id, "exp_01_b2");
    assert!(
        draft.master_resume.experience[0].bullets[0]
            .text
            .contains("Active Directory authentication")
    );
}

#[test]
fn test_02_mixed_bullet_formats_across_roles_and_synonym_keys() {
    let json = r#"{
        "master_resume": {
            "basics": { "name": "Morgan Lee" },
            "experience": [
                {
                    "company": "Alpha",
                    "title": "Eng I",
                    "start_date": "2021",
                    "bullets": ["Plain string bullet"]
                },
                {
                    "company": "Beta",
                    "title": "Eng II",
                    "start_date": "2022",
                    "bullets": [{ "text": "Object text bullet" }]
                },
                {
                    "company": "Gamma",
                    "title": "Eng III",
                    "start_date": "2023",
                    "bullets": [
                        { "id": "b1", "bullet": "Synonym bullet key" },
                        { "content": "Synonym content key" },
                        { "description": "Synonym description key" }
                    ]
                }
            ]
        }
    }"#;

    let env: VaultExtractionResponse = serde_json::from_str(json).unwrap();
    let mr = env.master_resume.into_master_resume().unwrap();
    assert_eq!(mr.experience.len(), 3);
    assert_eq!(mr.experience[0].bullets[0].id, "exp_01_b1");
    assert_eq!(mr.experience[0].bullets[0].text, "Plain string bullet");
    assert_eq!(mr.experience[1].bullets[0].id, "exp_02_b1");
    assert_eq!(mr.experience[1].bullets[0].text, "Object text bullet");
    assert_eq!(mr.experience[2].bullets[0].id, "exp_03_b1");
    assert_eq!(mr.experience[2].bullets[0].text, "Synonym bullet key");
    assert_eq!(mr.experience[2].bullets[1].text, "Synonym content key");
    assert_eq!(mr.experience[2].bullets[2].text, "Synonym description key");
}

#[test]
fn test_03_all_three_skill_shapes_normalize_to_skill_categories() {
    // Shape A: categorized objects with synonym keys (`name`/`group` + `skills`/`values`)
    let shape_a: FlexibleSkills = serde_json::from_str(
        r#"[
            { "category": "Systems", "items": ["Linux", "AD"] },
            { "group": "Cloud", "skills": ["Azure", "AWS"] },
            { "name": "Tools", "values": "Docker" }
        ]"#,
    )
    .unwrap();
    let cats_a = shape_a.into_skill_categories();
    assert_eq!(cats_a.len(), 3);
    assert_eq!(cats_a[0].category, "Systems");
    assert_eq!(cats_a[1].items, vec!["Azure", "AWS"]);
    assert_eq!(cats_a[2].items, vec!["Docker"]);

    // Shape B: key-value map
    let shape_b: FlexibleSkills = serde_json::from_str(
        r#"{ "Cloud": ["Azure", "S3"], "Networking": "Cisco IOS" }"#,
    )
    .unwrap();
    let cats_b = shape_b.into_skill_categories();
    assert_eq!(cats_b.len(), 2);
    assert!(cats_b.iter().any(|c| c.category == "Cloud" && c.items == vec!["Azure", "S3"]));
    assert!(cats_b.iter().any(|c| c.category == "Networking" && c.items == vec!["Cisco IOS"]));

    // Shape C: flat array of strings
    let shape_c: FlexibleSkills = serde_json::from_str(r#"["Azure", "Linux", "Cisco IOS"]"#).unwrap();
    let cats_c = shape_c.into_skill_categories();
    assert_eq!(cats_c.len(), 1);
    assert_eq!(cats_c[0].category, "Technical Skills");
    assert_eq!(cats_c[0].items, vec!["Azure", "Linux", "Cisco IOS"]);
}

#[test]
fn test_04_explicit_null_bomb_on_all_optional_fields() {
    let json = r#"{
        "master_resume": {
            "basics": {
                "name": "Casey Rivera",
                "first_name": null,
                "middle_name": null,
                "last_name": null,
                "headline": null,
                "email": null,
                "phone": null,
                "location": null,
                "linkedin": null,
                "github": null,
                "website": null,
                "work_authorization": null,
                "clearance": null,
                "summary": null
            },
            "experience": [{
                "company": "Northwind",
                "title": "Engineer",
                "location": null,
                "employment_type": null,
                "start_date": "Jan 2024",
                "end_date": null,
                "is_current": null,
                "bullets": null
            }],
            "projects": null,
            "education": [{
                "institution": "State University",
                "degree": "B.S.",
                "field": null,
                "start_date": null,
                "end_date": null,
                "gpa": null,
                "honors_or_coursework": null
            }],
            "certifications": null,
            "skills": null,
            "awards": null,
            "leadership_and_volunteer": null,
            "publications": null,
            "languages": null
        },
        "user_bio_markdown": null,
        "clarification_questions": null
    }"#;

    let env: VaultExtractionResponse = serde_json::from_str(json).unwrap();
    let mr = env.master_resume.into_master_resume().unwrap();
    assert_eq!(mr.basics.name, "Casey Rivera");
    assert!(!mr.experience[0].is_current);
    assert!(mr.projects.is_empty());
    assert!(mr.skills.is_empty());
    assert!(env.clarification_questions.is_empty());
}

#[test]
fn test_05_scalar_string_instead_of_array_coercion() {
    let json = r#"{
        "master_resume": {
            "basics": { "name": "Sam Patel" },
            "projects": [{
                "name": "Telemetry CLI",
                "tech_stack": "Rust",
                "bullets": "Built a fast metrics collector"
            }],
            "education": [{
                "institution": "UT Austin",
                "degree": "B.S.",
                "honors_or_coursework": "Dean's List"
            }]
        }
    }"#;

    let env: VaultExtractionResponse = serde_json::from_str(json).unwrap();
    let mr = env.master_resume.into_master_resume().unwrap();
    assert_eq!(mr.projects[0].technologies, vec!["Rust"]);
    assert_eq!(mr.projects[0].bullets[0].text, "Built a fast metrics collector");
    assert_eq!(mr.education[0].honors_or_coursework, vec!["Dean's List"]);

    #[derive(Deserialize)]
    struct ScalarWrapper {
        #[serde(deserialize_with = "deserialize_string_or_vec")]
        tags: Vec<String>,
    }
    let w: ScalarWrapper = serde_json::from_str(r#"{"tags": "Security"}"#).unwrap();
    assert_eq!(w.tags, vec!["Security"]);
}

#[test]
fn test_06_markdown_fences_chatter_bom_and_trailing_commas() {
    let dirty = "\u{FEFF}Sure! Here is your JSON:\n```json\n{\n  \"master_resume\": {\n    \"basics\": { \"name\": \"Jordan Mercer\", },\n    \"experience\": [{\n      \"company\": \"Alpha, } Systems\",\n      \"title\": \"DevOps\",\n      \"start_date\": \"2023\",\n      \"bullets\": [\"Cut spend $200k+\",],\n    },],\n  },\n}\n```\nHope this helps!";
    let sanitized = sanitize_llm_json(dirty);
    let env: VaultExtractionResponse =
        serde_json::from_str(&sanitized).expect("sanitized JSON with trailing commas parses cleanly");
    let mr = env.master_resume.into_master_resume().unwrap();
    assert_eq!(mr.experience[0].company, "Alpha, } Systems");
    assert_eq!(mr.experience[0].bullets[0].text, "Cut spend $200k+");
}

#[test]
fn test_07_unwrapped_vault_json_recovers_cleanly() {
    let unwrapped = r#"{
        "basics": { "name": "Dana Kim", "email": "dana@example.com" },
        "experience": [{
            "company": "CloudNine",
            "title": "SRE",
            "start_date": "Jun 2022",
            "bullets": ["Reduced pager alerts by 40%."]
        }],
        "skills": ["Kubernetes", "Go"]
    }"#;

    let env: VaultExtractionResponse = serde_json::from_str(unwrapped).unwrap();
    let mr = env.master_resume.into_master_resume().unwrap();
    assert_eq!(mr.basics.name, "Dana Kim");
    assert_eq!(mr.experience[0].id, "exp_01");
    assert_eq!(mr.skills[0].items, vec!["Kubernetes", "Go"]);
}

#[test]
fn test_08_match_score_float_string_and_null_coercion() {
    let messy_score = r#"{
        "hard_skills": 34.6,
        "experience_relevance": "28",
        "impact_specificity": 12.2,
        "preferred_domain": "11",
        "total": 999,
        "matched_requirements": "Rust",
        "partial_matches": null,
        "missing_requirements": [],
        "verdict": null,
        "extra_model_commentary": "ignored"
    }"#;

    let parsed: MatchScore = serde_json::from_str(messy_score).unwrap();
    let norm = parsed.normalize_and_validate().unwrap();
    assert_eq!(norm.hard_skills, 35);
    assert_eq!(norm.experience_relevance, 28);
    assert_eq!(norm.impact_specificity, 12);
    assert_eq!(norm.preferred_domain, 11);
    assert_eq!(norm.total, 86);
    assert_eq!(norm.matched_requirements, vec!["Rust"]);
    assert!(norm.partial_matches.is_empty());
}

#[tokio::test]
async fn test_09_replay_guided_qa_hallucinated_score_keys_triggers_auto_repair() {
    let dir = TempDir::new().unwrap();
    let paths = AppPaths::from_roots(&dir.path().join("app"), &dir.path().join("hist"));
    let vault = VaultStore::new(paths.clone());
    vault.ensure_sample_vault().unwrap();
    let db = Database::open(&paths.db_path).unwrap();

    // Attempt 1: model emits wrong nested `overall_score` / `category_scores` structure
    let bad_qa = serde_json::json!({
        "before_score": {
            "overall_score": 72,
            "category_scores": { "skills": 30, "experience": 22 }
        },
        "questions": []
    });

    // Attempt 2: repair succeeds with canonical MatchScore fields
    let fixed_qa = serde_json::json!({
        "before_score": {
            "hard_skills": 30,
            "experience_relevance": 22,
            "impact_specificity": 10,
            "preferred_domain": 10,
            "total": 72,
            "matched_requirements": ["Rust"],
            "partial_matches": [],
            "missing_requirements": ["Kubernetes"],
            "verdict": "Strong fit"
        },
        "questions": [{
            "id": "qa_01",
            "question": "Have you operated production Kubernetes clusters?",
            "classification": "UNKNOWN",
            "target_gap": "Kubernetes"
        }]
    });

    let mock = MockLlmProvider::with_responses(vec![bad_qa.to_string(), fixed_qa.to_string()]);
    let split = ModelSplit {
        primary_model: "mock-primary".into(),
        fast_model: Some("mock-fast".into()),
    };

    let res = run_qa_gap_analysis(
        &mock,
        &db,
        &vault,
        "Northwind",
        "Rust Engineer",
        "Need Rust and Kubernetes",
        &[],
        &split,
    )
    .await
    .expect("auto-repair retry should recover from hallucinated score keys");

    assert_eq!(res.before_score.total, 72);
    assert_eq!(res.questions.len(), 1);
    let captured = mock.captured_requests.lock().unwrap();
    assert_eq!(captured.len(), 2, "expected initial attempt + 1 repair retry");
    assert!(captured[1].user_prompt.contains("failed schema parsing"));
}

#[tokio::test]
async fn test_10_mode_c_review_with_nulls_omitted_arrays_and_extra_keys() {
    let dir = TempDir::new().unwrap();
    let paths = AppPaths::from_roots(&dir.path().join("app"), &dir.path().join("hist"));
    let vault = VaultStore::new(paths.clone());
    vault.ensure_sample_vault().unwrap();
    let db = Database::open(&paths.db_path).unwrap();

    let review_json = r#"{
        "match_score": null,
        "strength_summary": "Concise systems bullets with real telemetry numbers.",
        "bullet_diagnostics": null,
        "missing_requirements": "Kubernetes",
        "top_5_fixes": [{
            "title": "Add latency percentile",
            "rationale": null,
            "gap_question": "What was p99 latency?"
        }],
        "notes": "harmless helper key",
        "scale": "medium"
    }"#;

    let parsed_direct: ResumeReviewResult = serde_json::from_str(review_json).unwrap();
    assert!(parsed_direct.match_score.is_none());
    assert_eq!(parsed_direct.missing_requirements, vec!["Kubernetes"]);
    assert!(parsed_direct.bullet_diagnostics.is_empty());

    let mock = MockLlmProvider::with_responses(vec![review_json.to_string()]);
    let split = ModelSplit {
        primary_model: "mock-primary".into(),
        fast_model: None,
    };
    let res = run_resume_review(&mock, &db, &vault, None, None, None, &[], &split)
        .await
        .expect("Mode C review with nulls and extra keys should parse cleanly");
    assert_eq!(res.top_5_fixes.len(), 1);
    assert!(res.match_score.is_none());
}

#[tokio::test]
async fn test_11_diagnostic_log_writes_untruncated_raw_output_on_parse_failure() {
    let dir = TempDir::new().unwrap();
    let log_path = dir.path().join("logs").join("last_llm_error.json");
    let long_tail = "X".repeat(1200);
    let broken_output = format!("Here is invalid JSON: {{\"partial\": \"{}\"", long_tail);

    let mock = MockLlmProvider::with_responses(vec![broken_output.clone()]);
    let req = CompletionRequest {
        model: "test-model".into(),
        system_prompt: "sys".into(),
        user_prompt: "usr".into(),
        temperature: Some(0.1),
        max_tokens: Some(500),
        json_schema: None,
        schema_name: Some("broken_test".into()),
    };

    let err = complete_json_with_diagnostics::<serde_json::Value>(
        &mock,
        &req,
        "test_op",
        "{ partial: string }",
        Some(&log_path),
    )
    .await
    .unwrap_err();
    assert!(err.to_string().contains("test_op"));
    assert!(log_path.is_file(), "diagnostic file must exist");

    let saved = std::fs::read_to_string(&log_path).unwrap();
    let diag: LlmErrorDiagnostic = serde_json::from_str(&saved).unwrap();
    assert_eq!(diag.operation, "test_op");
    assert_eq!(diag.model, "test-model");
    assert_eq!(diag.attempts.len(), 1);
    assert_eq!(diag.attempts[0].raw_output, broken_output);
    assert!(diag.attempts[0].raw_output.len() > 1200);
}

#[tokio::test]
async fn test_12_e2e_messy_llm_vault_ingestion_to_master_resume_and_clean_pdf() {
    let messy_response = "\u{FEFF}Certainly! Here is your extracted resume:\n```json\n{\n\
        \"basics\": {\n\
            \"full_name\": \"Jordan   Mercer\",\n\
            \"headline\": \"Infrastructure & Security Engineer\",\n\
            \"email\": \"jordan.mercer@example.com\",\n\
            \"phone\": \"512-555-0100\",\n\
            \"location\": \"Austin, TX\",\n\
            \"github\": null,\n\
            \"website\": null,\n\
            \"summary\": \"Built Linux & C# tooling saving \\$200k+ annually.\",\n\
        },\n\
        \"experience\": [\n\
            {\n\
                \"company\": \"Northstar Telemetry\",\n\
                \"title\": \"Systems Engineer\",\n\
                \"start_date\": \"May 2024\",\n\
                \"end_date\": \"Present\",\n\
                \"is_current\": \"true\",\n\
                \"bullets\": [\n\
                    \"Resolved Active Directory authentication latency cutting spend by $200k+ with C# workers.\",\n\
                    { \"bullet\": \"Deployed Prometheus alerts across 42 bare-metal hosts.\" }\n\
                ],\n\
            }\n\
        ],\n\
        \"education\": [{\n\
            \"institution\": \"Texas A&M University\",\n\
            \"degree\": \"B.S.\",\n\
            \"field_of_study\": \"Computer Science\",\n\
            \"graduation_date\": \"Expected Dec 2026\",\n\
            \"honors_or_coursework\": \"Distributed Systems\",\n\
        }],\n\
        \"certifications\": [{\n\
            \"name\": \"CompTIA Network+\",\n\
            \"credential_code\": \"N10-009\",\n\
            \"status\": \"Active\",\n\
        }],\n\
        \"skills\": {\n\
            \"Systems & Cloud\": [\"Linux\", \"Active Directory\"],\n\
            \"Languages\": [\"Rust\", \"C#\"]\n\
        },\n\
        \"projects\": null,\n\
        \"awards\": null,\n\
        \"user_bio_draft\": \"# User Bio\\nPractical engineer.\",\n\
        \"clarification_questions\": null,\n\
    }\n```\nLet me know if you need edits!";

    let mock = MockLlmProvider::with_responses(vec![messy_response.to_string()]);
    let draft = extract_vault_with_llm_and_log(&mock, "mock-model", "raw text", None, None, None)
        .await
        .expect("messy LLM extraction must succeed cleanly");

    assert_eq!(draft.master_resume.basics.name, "Jordan Mercer");
    assert!(draft.master_resume.experience[0].is_current);
    assert_eq!(draft.master_resume.experience[0].bullets[0].id, "exp_01_b1");
    assert_eq!(draft.master_resume.certifications[0].id, "cert_01");

    let pdf = compile_sample_resume_pdf(&draft.master_resume, &PdfRenderOptions::default()).unwrap();
    assert_eq!(pdf.page_count, 1);
    let pdf_text = extract_pdf_text(&pdf.bytes).unwrap();
    assert!(pdf_text.contains("Northstar Telemetry"));
    assert!(pdf_text.contains("Systems Engineer"));
    assert!(pdf_text.contains("May 2024"));
    assert!(pdf_text.contains("Expected Dec 2026"));
    assert!(pdf_text.contains("$200k+"));
    assert!(pdf_text.contains("N10-009"));
    assert!(pdf_text.contains("C#"));
    for forbidden in [r"\$", "source_ids", "primary_source_id", "text:", "Verify Company"] {
        assert!(!pdf_text.contains(forbidden), "PDF leaked {forbidden}");
    }
}

#[test]
fn test_13_vault_extraction_rejects_placeholder_strings_from_llm() {
    let placeholder_payload = r#"{
        "master_resume": {
            "basics": { "name": "Taylor Brooks" },
            "experience": [{
                "company": "Imported Role (Verify Company)",
                "title": "Engineer",
                "start_date": "YYYY-MM",
                "bullets": ["Did things"]
            }]
        }
    }"#;

    let parsed: VaultExtractionResponse = serde_json::from_str(placeholder_payload).unwrap();
    let res = parsed.master_resume.into_master_resume();
    assert!(res.is_err(), "placeholder entries must be rejected");
}

#[test]
fn test_14_flexible_bool_and_u32_coercion() {
    #[derive(Deserialize)]
    struct ScalarMix {
        #[serde(deserialize_with = "deserialize_flexible_bool")]
        a: bool,
        #[serde(deserialize_with = "deserialize_flexible_bool")]
        b: bool,
        #[serde(deserialize_with = "deserialize_flexible_bool")]
        c: bool,
        #[serde(deserialize_with = "deserialize_flexible_u32")]
        n1: u32,
        #[serde(deserialize_with = "deserialize_flexible_u32")]
        n2: u32,
        #[serde(deserialize_with = "deserialize_flexible_u32")]
        n3: u32,
    }

    let mix: ScalarMix = serde_json::from_str(
        r#"{ "a": "yes", "b": 0, "c": null, "n1": "42", "n2": 35.6, "n3": null }"#,
    )
    .unwrap();
    assert!(mix.a);
    assert!(!mix.b);
    assert!(!mix.c);
    assert_eq!(mix.n1, 42);
    assert_eq!(mix.n2, 36);
    assert_eq!(mix.n3, 0);
}

#[tokio::test]
async fn test_15_mode_a_tolerant_draft_ignores_extra_fields_and_completes() {
    let dir = TempDir::new().unwrap();
    let paths = AppPaths::from_roots(&dir.path().join("app"), &dir.path().join("hist"));
    let vault = VaultStore::new(paths.clone());
    vault.ensure_sample_vault().unwrap();
    let mut mr = sample_master_resume();
    assign_canonical_ids(&mut mr);
    vault.save_master_resume(&mr).unwrap();
    let db = Database::open(&paths.db_path).unwrap();

    // Direct deserialization of TailoredResumeDraft with unknown keys and null lists
    let draft_json = r#"{
        "headline": "Systems Engineer",
        "summary": { "text": "Systems engineer with 5 years building Rust.", "source_ids": "basics_summary" },
        "experience": [{
            "exp_id": "exp_01",
            "bullets": [{ "bullet": "Built a Rust log ingestion daemon processing 45,000 events/sec with 38% lower memory usage.", "source_ids": ["exp_01_b1"] }],
            "notes": "ignored extra key"
        }],
        "projects": null,
        "education": [{ "edu_id": "edu_01" }],
        "certifications": null,
        "skills": [{ "name": "Languages", "skills": [{ "name": "Rust", "source_ids": ["skill_01"] }] }],
        "extra_meta": 123
    }"#;
    let parsed_draft: TailoredResumeDraft = serde_json::from_str(draft_json).unwrap();
    assert_eq!(parsed_draft.summary.as_ref().unwrap().source_ids, vec!["basics_summary"]);
    assert_eq!(parsed_draft.skills[0].items[0].name, "Rust");

    // Full Mode A execution through mock returning messy JSON envelope with chatter + floats
    let mode_a_raw = r#"```json
    {
        "before_score": { "hard_skills": 30.2, "experience_relevance": "22", "impact_specificity": 10, "preferred_domain": 10, "matched_requirements": "Rust", "partial_matches": null, "missing_requirements": [] },
        "after_score": { "hard_skills": 35, "experience_relevance": "25", "impact_specificity": 13, "preferred_domain": 12, "matched_requirements": ["Rust"], "partial_matches": null, "missing_requirements": [] },
        "resume": {
            "headline": null,
            "summary": { "text": "Systems engineer with 5 years building Rust services.", "source_ids": "basics_summary" },
            "experience": [{
                "exp_id": "exp_01",
                "bullets": [{ "text": "Built a Rust log ingestion daemon processing 45,000 events/sec with 38% lower memory usage.", "source_ids": "exp_01_b1" }]
            }],
            "education": [{ "edu_id": "edu_01" }],
            "certifications": null,
            "projects": null,
            "skills": [{ "category": "Languages", "items": [{ "name": "Rust", "source_ids": "skill_01" }] }]
        },
        "cover_letter": {
            "greeting": "Hello Hiring Team,",
            "paragraphs": [{ "text": "At Northstar Telemetry, I built a Rust log ingestion daemon processing 45,000 events/sec with 38% lower memory usage.", "source_ids": "exp_01_b1" }],
            "signoff": "Sincerely,\nJordan Mercer"
        },
    }
    ```"#;

    let mock = MockLlmProvider::with_responses(vec![mode_a_raw.to_string()]);
    let split = ModelSplit {
        primary_model: "mock-primary".into(),
        fast_model: None,
    };
    let out = run_auto_generate(
        &mock,
        &db,
        &vault,
        GenerationRequest {
            company: "Northwind",
            role: "Rust Engineer",
            job_url: None,
            jd_text: "Rust services",
            selected_ref_ids: &[],
            model_split: &split,
            voice_config: &VoiceConfig::default(),
            manual_override: false,
        },
    )
    .await
    .expect("Mode A should cleanly parse resilient messy LLM JSON");
    assert!(out.verification.passed, "violations: {:?}", out.verification.violations);
    assert_eq!(out.after_score.total, 85);
}

#[tokio::test]
async fn test_16_vault_finalize_merge_handles_messy_json_and_synonyms() {
    let dir = TempDir::new().unwrap();
    let log_path = dir.path().join("logs").join("last_llm_error.json");
    let mut initial = sample_master_resume();
    assign_canonical_ids(&mut initial);

    let messy_merge = r##"Here is the updated Vault:
    ```json
    {
        "basics": {
            "full_name": "Jordan Mercer",
            "github": null,
            "website": null,
        },
        "experience": [{
            "company": "Northstar Telemetry",
            "title": "Systems Engineer",
            "start_date": "Mar 2023",
            "end_date": null,
            "is_current": "yes",
            "bullets": ["Built a Rust log ingestion daemon processing 45,000 events/sec with 38% lower memory usage."]
        }],
        "skills": { "Languages": ["Rust", "Go"] },
        "user_bio_draft": "# User Bio\nDirect technical style.",
    }
    ```"##;

    let mock = MockLlmProvider::with_responses(vec![messy_merge.to_string()]);
    let (merged, bio) = finalize_vault_with_llm_and_log(
        &mock,
        "mock-model",
        initial,
        String::new(),
        &[VaultClarificationAnswer {
            id: "vq_01".into(),
            question: "Still working there?".into(),
            answer: "Yes".into(),
            skipped: false,
        }],
        Some(&log_path),
    )
    .await
    .expect("finalize merge should handle unwrapped + string bullets + skill map + user_bio_draft");

    assert!(merged.experience[0].is_current);
    assert_eq!(merged.experience[0].id, "exp_01");
    assert_eq!(merged.experience[0].bullets[0].id, "exp_01_b1");
    assert_eq!(merged.skills[0].id, "skill_01");
    assert!(bio.raw_markdown.contains("Direct technical style."));

    // Silence unused import warning if FlexibleBullet is tested implicitly
    let _: FlexibleBullet = serde_json::from_str(r#""plain""#).unwrap();
}
