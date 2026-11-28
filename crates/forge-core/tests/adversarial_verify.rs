use std::path::Path;

use forge_core::db::Database;
use forge_core::llm::{MockLlmProvider, ModelSplit};
use forge_core::pipeline::{
    GenerationRequest, QaUserAnswer, export_verified_pdfs, run_auto_generate,
    run_qa_gap_analysis, run_qa_synthesize, run_resume_review,
};
use forge_core::scoring::MatchScore;
use forge_core::vault::{AppPaths, GroundingContext, UserBio, VaultStore, sample_master_resume};
use forge_core::verify::entity_lock::{
    DraftBullet, DraftCertRef, DraftEducationRef, DraftExperienceSelection, DraftProjectSelection,
    DraftSkillCategory, DraftSkillItem, GroundedText, TailoredCoverLetterDraft,
    TailoredResumeDraft,
};
use forge_core::verify::voice::VoiceConfig;
use forge_core::verify::{ViolationLayer, verify_and_assemble};

fn test_context() -> GroundingContext {
    GroundingContext {
        master_resume: sample_master_resume(),
        user_bio: UserBio::from_markdown(
            "## Writing Style Samples\n- Built a Rust daemon handling 45,000 events/sec.\n",
        ),
        reference_docs: vec![],
        qa_answers: vec![],
    }
}

fn clean_drafts() -> (TailoredResumeDraft, TailoredCoverLetterDraft) {
    let resume = TailoredResumeDraft {
        headline: Some("Senior Systems Engineer".into()),
        summary: Some(GroundedText {
            text: "Systems engineer with 5 years building Rust services and Linux automation."
                .into(),
            source_ids: vec!["basics_summary".into()],
        }),
        experience: vec![DraftExperienceSelection {
            exp_id: "exp_01".into(),
            company_override: None,
            title_override: None,
            start_date_override: None,
            end_date_override: None,
            bullets: vec![DraftBullet {
                text: "Built a Rust log ingestion daemon processing 45,000 events/sec with 38% lower memory usage."
                    .into(),
                source_ids: vec!["exp_01_b1".into()],
                primary_source_id: Some("exp_01_b1".into()),
            }],
        }],
        projects: vec![DraftProjectSelection {
            proj_id: "proj_01".into(),
            name_override: None,
            technologies: vec!["Rust".into(), "SQLite".into()],
            bullets: vec![DraftBullet {
                text: "Built an encrypted incremental backup CLI in Rust supporting 50 GB snapshots."
                    .into(),
                source_ids: vec!["proj_01_b1".into()],
                primary_source_id: Some("proj_01_b1".into()),
            }],
        }],
        education: vec![DraftEducationRef {
            edu_id: "edu_01".into(),
            institution_override: None,
            degree_override: None,
            end_date_override: None,
        }],
        certifications: vec![DraftCertRef {
            cert_id: "cert_01".into(),
            name_override: None,
        }],
        skills: vec![DraftSkillCategory {
            category: "Core".into(),
            items: vec![
                DraftSkillItem {
                    name: "Rust".into(),
                    source_ids: vec!["skill_01".into()],
                },
                DraftSkillItem {
                    name: "SQLite".into(),
                    source_ids: vec!["skill_02".into()],
                },
            ],
        }],
    };

    let cl = TailoredCoverLetterDraft {
        greeting: "Hello Hiring Team,".into(),
        paragraphs: vec![
            GroundedText {
                text: "At Northstar Telemetry, I built a Rust log ingestion daemon processing 45,000 events/sec with 38% lower memory usage."
                    .into(),
                source_ids: vec!["exp_01_b1".into()],
            },
            GroundedText {
                text: "I also migrated 14 internal SQLite and PostgreSQL analytics pipelines with zero downtime."
                    .into(),
                source_ids: vec!["exp_01_b3".into()],
            },
        ],
        signoff: "Sincerely,\nJordan Mercer".into(),
    };

    (resume, cl)
}

#[test]
fn adversarial_rejects_invented_metrics() {
    let ctx = test_context();
    let (mut resume, mut cl) = clean_drafts();
    // Inject fabricated 40% and $2M metrics not in exp_01_b1
    resume.experience[0].bullets[0].text =
        "Built a Rust log daemon processing 45,000 events/sec, reducing costs by $2M and latency by 40%."
            .into();
    cl.paragraphs[0].text = "I improved throughput by 5x at Northstar Telemetry.".into();

    let out = verify_and_assemble(
        &ctx,
        &resume,
        &cl,
        "Acme",
        "Systems Engineer",
        "2026-11-28",
        &VoiceConfig::default(),
    );
    assert!(!out.report.passed);
    let metric_errors: Vec<_> = out
        .report
        .violations
        .iter()
        .filter(|v| v.layer == ViolationLayer::MetricIntegrity)
        .collect();
    assert_eq!(metric_errors.len(), 3, "got: {metric_errors:?}");
}

#[test]
fn adversarial_rejects_hallucinated_skills_and_routes_to_missing() {
    let ctx = test_context();
    let (mut resume, cl) = clean_drafts();
    resume.skills[0].items.push(DraftSkillItem {
        name: "Kubernetes".into(),
        source_ids: vec!["skill_02".into()],
    });
    resume.projects[0].technologies.push("GraphQL".into());

    let out = verify_and_assemble(
        &ctx,
        &resume,
        &cl,
        "Acme",
        "Systems Engineer",
        "2026-11-28",
        &VoiceConfig::default(),
    );
    assert!(!out.report.passed);
    assert!(
        out.report
            .routed_missing_skills
            .contains(&"Kubernetes".to_string())
    );
    assert!(
        out.report
            .routed_missing_skills
            .contains(&"GraphQL".to_string())
    );
    // Must NEVER appear in assembled VerifiedResume skills/technologies
    assert!(!out.resume.skills[0].items.contains(&"Kubernetes".to_string()));
    assert!(!out.resume.projects[0].technologies.contains(&"GraphQL".to_string()));
}

#[test]
fn adversarial_entity_lock_blocks_altered_employers_titles_dates_and_injects_canonical() {
    let ctx = test_context();
    let (mut resume, cl) = clean_drafts();
    resume.experience[0].company_override = Some("Google DeepMind".into());
    resume.experience[0].title_override = Some("VP of Engineering".into());
    resume.experience[0].start_date_override = Some("2018-01".into());
    resume.education[0].institution_override = Some("MIT".into());
    resume.certifications[0].name_override = Some("CISSP".into());

    let out = verify_and_assemble(
        &ctx,
        &resume,
        &cl,
        "Acme",
        "Systems Engineer",
        "2026-11-28",
        &VoiceConfig::default(),
    );
    assert!(!out.report.passed);
    let lock_errors: Vec<_> = out
        .report
        .violations
        .iter()
        .filter(|v| v.layer == ViolationLayer::EntityLock)
        .collect();
    assert_eq!(lock_errors.len(), 5, "got: {lock_errors:?}");
    // Canonical fields from MasterResume are ALWAYS injected
    assert_eq!(out.resume.experience[0].company, "Northstar Telemetry");
    assert_eq!(out.resume.experience[0].title, "Senior Systems Engineer");
    assert_eq!(out.resume.experience[0].start_date, "Mar 2023");
    assert_eq!(
        out.resume.education[0].institution,
        "University of Texas at Austin"
    );
    assert_eq!(out.resume.certifications[0].name, "CompTIA Linux+");
}

#[test]
fn adversarial_rejects_missing_or_unknown_source_ids() {
    let ctx = test_context();
    let (mut resume, mut cl) = clean_drafts();
    resume.experience[0].bullets[0].source_ids = vec![];
    cl.paragraphs[1].source_ids = vec!["exp_99_b42".into()];

    let out = verify_and_assemble(
        &ctx,
        &resume,
        &cl,
        "Acme",
        "Systems Engineer",
        "2026-11-28",
        &VoiceConfig::default(),
    );
    assert!(!out.report.passed);
    let prov_errors: Vec<_> = out
        .report
        .violations
        .iter()
        .filter(|v| v.layer == ViolationLayer::SourceProvenance)
        .collect();
    assert_eq!(prov_errors.len(), 2, "got: {prov_errors:?}");
}

#[test]
fn adversarial_catches_banned_buzzwords_and_generic_cover_letter_openings() {
    let ctx = test_context();
    let (mut resume, mut cl) = clean_drafts();
    resume.experience[0].bullets[0].text =
        "Spearheaded a cutting-edge Rust log daemon processing 45,000 events/sec with 38% lower memory."
            .into();
    cl.paragraphs[0].text =
        "I am thrilled to apply! I leveraged robust Rust systems processing 45,000 events/sec with 38% lower memory."
            .into();

    let out = verify_and_assemble(
        &ctx,
        &resume,
        &cl,
        "Acme",
        "Systems Engineer",
        "2026-11-28",
        &VoiceConfig::default(),
    );
    assert!(!out.report.passed);
    let voice_errors: Vec<_> = out
        .report
        .violations
        .iter()
        .filter(|v| v.layer == ViolationLayer::VoiceLinter)
        .collect();
    // Expect: spearheaded, cutting-edge, thrilled to apply (cliche + generic opening), leveraged, robust
    assert!(voice_errors.len() >= 4, "got: {voice_errors:?}");

    // Manual override gate must block PDF export when errors are unresolved
    let blocked = export_verified_pdfs(&out.resume, &out.cover_letter, false);
    assert!(blocked.is_err());
    let allowed = export_verified_pdfs(&out.resume, &out.cover_letter, true);
    assert!(allowed.is_ok());
}

#[tokio::test]
async fn end_to_end_auto_repair_loop_fixes_hallucination_and_exports_history() {
    let dir = tempfile::tempdir().unwrap();
    let paths = AppPaths::from_roots(&dir.path().join("app"), &dir.path().join("hist"));
    let vault = VaultStore::new(paths.clone());
    vault.ensure_sample_vault().unwrap();
    let db = Database::open(&paths.db_path).unwrap();

    // Response 1: contains invented metric '99%' and banned cliche 'spearheaded'
    let bad_json = serde_json::json!({
        "before_score": {
            "hard_skills": 30, "experience_relevance": 22, "impact_specificity": 10, "preferred_domain": 10,
            "total": 72, "matched_requirements": ["Rust", "SQLite"], "partial_matches": [], "missing_requirements": ["Kubernetes"],
            "verdict": "Solid systems fit."
        },
        "after_score": {
            "hard_skills": 34, "experience_relevance": 25, "impact_specificity": 13, "preferred_domain": 12,
            "total": 84, "matched_requirements": ["Rust", "SQLite"], "partial_matches": [], "missing_requirements": ["Kubernetes"],
            "verdict": "Strong tailored match."
        },
        "resume": {
            "headline": "Senior Systems Engineer",
            "summary": { "text": "Systems engineer with 5 years building Rust services and Linux automation.", "source_ids": ["basics_summary"] },
            "experience": [{
                "exp_id": "exp_01",
                "bullets": [{
                    "text": "Spearheaded a Rust log daemon processing 45,000 events/sec with 99% lower memory usage.",
                    "source_ids": ["exp_01_b1"],
                    "primary_source_id": "exp_01_b1"
                }]
            }],
            "projects": [{
                "proj_id": "proj_01",
                "technologies": ["Rust", "SQLite"],
                "bullets": [{
                    "text": "Built an encrypted incremental backup CLI in Rust supporting 50 GB snapshots.",
                    "source_ids": ["proj_01_b1"],
                    "primary_source_id": "proj_01_b1"
                }]
            }],
            "education": [{"edu_id": "edu_01"}],
            "certifications": [{"cert_id": "cert_01"}],
            "skills": [{"category": "Languages", "items": [{"name": "Rust", "source_ids": ["skill_01"]}]}]
        },
        "cover_letter": {
            "greeting": "Hello Hiring Team,",
            "paragraphs": [
                { "text": "At Northstar Telemetry, I built a Rust log ingestion daemon processing 45,000 events/sec with 38% lower memory usage.", "source_ids": ["exp_01_b1"] },
                { "text": "I also migrated 14 internal SQLite and PostgreSQL analytics pipelines with zero downtime.", "source_ids": ["exp_01_b3"] }
            ],
            "signoff": "Sincerely,\nJordan Mercer"
        }
    });

    // Response 2 (targeted repair): fixes 'Spearheaded' -> 'Built' and '99%' -> '38%'
    let fixed_json = bad_json
        .to_string()
        .replace("Spearheaded", "Built")
        .replace("99%", "38%");

    let mock = MockLlmProvider::with_responses(vec![bad_json.to_string(), fixed_json]);
    let split = ModelSplit {
        primary_model: "mock-primary".into(),
        fast_model: Some("mock-fast".into()),
    };
    let voice_cfg = VoiceConfig::default();

    let result = run_auto_generate(
        &mock,
        &db,
        &vault,
        GenerationRequest {
            company: "Northwind Systems",
            role: "Rust Platform Engineer",
            job_url: Some("https://example.com/jobs/1"),
            jd_text: "Need Rust, SQLite, Linux automation, Kubernetes.",
            selected_ref_ids: &[],
            model_split: &split,
            voice_config: &voice_cfg,
            manual_override: false,
        },
    )
    .await
    .unwrap();

    assert!(result.verification.repair_attempted);
    assert!(result.verification.passed, "violations: {:?}", result.verification.violations);
    assert_eq!(result.after_score.total, 84);
    assert_eq!(result.resume_pdf.as_ref().unwrap().page_count, 1);
    assert!(result.cover_letter_pdf.as_ref().unwrap().page_count >= 1);

    // Verify repair prompt actually cited the offending tokens
    let reqs = mock.captured_requests.lock().unwrap();
    assert_eq!(reqs.len(), 2);
    assert!(reqs[1].user_prompt.contains("99%"));
    assert!(reqs[1].user_prompt.contains("spearheaded"));

    // Verify history folder files on disk
    let folder = Path::new(result.folder_path.as_ref().unwrap());
    assert!(folder.join("Resume_Northwind_Systems_Rust_Platform_Engineer.pdf").exists());
    assert!(folder.join("CoverLetter_Northwind_Systems_Rust_Platform_Engineer.pdf").exists());
    assert!(folder.join("resume.yaml").exists());
    assert!(folder.join("cover_letter.md").exists());
    assert!(folder.join("job_description.txt").exists());
    assert!(folder.join("audit_metadata.json").exists());

    // Collision-safe duplicate company/role run appends suffix instead of overwriting
    let mock2 = MockLlmProvider::with_responses(vec![
        bad_json
            .to_string()
            .replace("Spearheaded", "Built")
            .replace("99%", "38%"),
    ]);
    let result2 = run_auto_generate(
        &mock2,
        &db,
        &vault,
        GenerationRequest {
            company: "Northwind Systems",
            role: "Rust Platform Engineer",
            job_url: Some("https://example.com/jobs/1"),
            jd_text: "Need Rust, SQLite, Linux automation, Kubernetes.",
            selected_ref_ids: &[],
            model_split: &split,
            voice_config: &voice_cfg,
            manual_override: false,
        },
    )
    .await
    .unwrap();
    let folder2 = Path::new(result2.folder_path.as_ref().unwrap());
    assert_ne!(folder, folder2);
    assert!(folder2.to_string_lossy().ends_with("_2"));
}

#[tokio::test]
async fn mode_b_qa_saves_ref_doc_and_mode_c_review_validates_score() {
    let dir = tempfile::tempdir().unwrap();
    let paths = AppPaths::from_roots(&dir.path().join("app"), &dir.path().join("hist"));
    let vault = VaultStore::new(paths.clone());
    vault.ensure_sample_vault().unwrap();
    let db = Database::open(&paths.db_path).unwrap();

    let gap_resp = serde_json::json!({
        "before_score": {
            "hard_skills": 28, "experience_relevance": 22, "impact_specificity": 10, "preferred_domain": 8,
            "total": 68, "matched_requirements": ["Rust"], "partial_matches": [], "missing_requirements": ["Terraform"],
            "verdict": "Needs Terraform clarity."
        },
        "questions": [{
            "id": "qa_01",
            "question": "Have you provisioned cloud resources using Terraform?",
            "classification": "UNKNOWN",
            "target_gap": "Terraform"
        }]
    });

    let synth_resp = serde_json::json!({
        "before_score": {
            "hard_skills": 28, "experience_relevance": 22, "impact_specificity": 10, "preferred_domain": 8,
            "total": 68, "matched_requirements": ["Rust"], "partial_matches": [], "missing_requirements": ["Terraform"],
            "verdict": "Initial baseline."
        },
        "after_score": {
            "hard_skills": 35, "experience_relevance": 25, "impact_specificity": 12, "preferred_domain": 10,
            "total": 82, "matched_requirements": ["Rust", "Terraform"], "partial_matches": [], "missing_requirements": [],
            "verdict": "Gap closed via Q&A."
        },
        "resume": {
            "headline": "Platform Engineer",
            "summary": { "text": "Systems engineer with 5 years building Rust services.", "source_ids": ["basics_summary"] },
            "experience": [{
                "exp_id": "exp_01",
                "bullets": [{
                    "text": "Built a Rust log ingestion daemon processing 45,000 events/sec with 38% lower memory usage.",
                    "source_ids": ["exp_01_b1"],
                    "primary_source_id": "exp_01_b1"
                }]
            }],
            "projects": [],
            "education": [{"edu_id": "edu_01"}],
            "certifications": [],
            "skills": [{
                "category": "Infra",
                "items": [
                    { "name": "Rust", "source_ids": ["skill_01"] },
                    { "name": "Terraform", "source_ids": ["qa_01"] }
                ]
            }]
        },
        "cover_letter": {
            "greeting": "Hello Team,",
            "paragraphs": [{
                "text": "At Northstar Telemetry, I built a Rust daemon processing 45,000 events/sec and managed 12 Terraform modules.",
                "source_ids": ["exp_01_b1", "qa_01"]
            }],
            "signoff": "Regards,\nJordan Mercer"
        }
    });

    let review_resp = serde_json::json!({
        "match_score": {
            "hard_skills": 32, "experience_relevance": 24, "impact_specificity": 11, "preferred_domain": 10,
            "total": 999, "matched_requirements": ["Rust"], "partial_matches": [], "missing_requirements": ["Kafka"],
            "verdict": "Strong Rust background."
        },
        "strength_summary": "Concrete metrics in telemetry work.",
        "bullet_diagnostics": [{
            "bullet_id": "exp_02_b2",
            "original_text": "Wrote Go and Bash CLI tooling to rotate TLS certificates.",
            "issue": "Missing rotation frequency.",
            "rewrite_options": ["Wrote Go and Bash CLI tooling rotating TLS certificates every [ADD REAL METRIC: N days] across 6 VPCs."]
        }],
        "missing_requirements": ["Kafka"],
        "top_5_fixes": [{
            "title": "Add Kafka throughput if applicable",
            "rationale": "JD asks for streaming pipelines.",
            "gap_question": "Have you operated Kafka or similar brokers?"
        }]
    });

    let mock = MockLlmProvider::with_responses(vec![
        gap_resp.to_string(),
        synth_resp.to_string(),
        review_resp.to_string(),
    ]);
    let split = ModelSplit {
        primary_model: "primary".into(),
        fast_model: Some("fast".into()),
    };

    let gaps = run_qa_gap_analysis(
        &mock,
        &db,
        &vault,
        "CloudScale",
        "Platform Engineer",
        "Need Rust and Terraform.",
        &[],
        &split,
    )
    .await
    .unwrap();
    assert_eq!(gaps.questions.len(), 1);
    assert_eq!(gaps.before_score.total, 68);

    let synth = run_qa_synthesize(
        &mock,
        &db,
        &vault,
        &[QaUserAnswer {
            question_id: "qa_01".into(),
            question_text: gaps.questions[0].question.clone(),
            classification: "UNKNOWN".into(),
            target_gap: "Terraform".into(),
            answer_text: "Authored 12 Terraform modules for AWS VPCs.".into(),
            skipped: false,
            save_to_reference_vault: true,
        }],
        GenerationRequest {
            company: "CloudScale",
            role: "Platform Engineer",
            job_url: None,
            jd_text: "Need Rust and Terraform.",
            selected_ref_ids: &[],
            model_split: &split,
            voice_config: &VoiceConfig::default(),
            manual_override: false,
        },
    )
    .await
    .unwrap();

    assert!(synth.verification.passed, "violations: {:?}", synth.verification.violations);
    let refs = db.list_reference_docs().unwrap();
    assert_eq!(refs.len(), 1);
    assert_eq!(refs[0].id, "ref_01");
    assert_eq!(db.list_qa_sessions(&synth.application_id).unwrap().len(), 1);

    // Mode C review normalizes bad LLM total (999 -> 77)
    let review = run_resume_review(
        &mock,
        &db,
        &vault,
        Some("CloudScale"),
        Some("Platform Engineer"),
        Some("Need Rust and Kafka"),
        &[],
        &split,
    )
    .await
    .unwrap();
    let score: MatchScore = review.match_score.unwrap();
    assert_eq!(score.total, 32 + 24 + 11 + 10);
}
