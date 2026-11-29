use forge_core::db::Database;
use forge_core::llm::{MockLlmProvider, ModelSplit};
use forge_core::pipeline::{GenerationRequest, run_auto_generate};
use forge_core::render::{count_pdf_pages_lopdf, render_cover_letter_pdf, render_resume_pdf};
use forge_core::vault::import::extract_pdf_text;
use forge_core::vault::{
    AppPaths, Basics, BulletItem, CertificationEntry, EducationEntry, ExperienceEntry,
    MasterResume, ReferenceDoc, SkillCategory, VaultStore, assign_canonical_ids, detect_placeholders,
};
use forge_core::verify::entity_lock::{
    GroundedText, VerifiedBullet, VerifiedCoverLetter, VerifiedExperience, VerifiedResume,
    VerifiedSkillCategory,
};
use forge_core::verify::voice::VoiceConfig;
use tempfile::TempDir;

#[test]
fn production_pdf_renderer_strips_provenance_unescapes_symbols_and_enforces_one_page() {
    let mut bullets = vec![
        VerifiedBullet {
            text: "Architected C# and Rust distributed telemetry saving $200k+ annually at 100% schema fidelity."
                .into(),
            source_ids: vec!["ref_02".into()],
            primary_source_id: Some("ref_02".into()),
        },
        VerifiedBullet {
            text: r"Hardened endpoint telemetry for N10-009 compliance reducing cloud spend by \$200k+."
                .into(),
            source_ids: vec!["exp_01_b1".into(), "ref_02".into()],
            primary_source_id: Some("ref_02".into()),
        },
    ];
    // Add 10 additional lower-priority bullets (12 total under one role) to trigger 1-page trim.
    for idx in 1..=10 {
        bullets.push(VerifiedBullet {
            text: format!(
                "Automated multi-region CI validation pipeline #{idx} covering nightly smoke checks and release checksums across worker fleets."
            ),
            source_ids: vec!["exp_01_b1".into()],
            primary_source_id: Some("exp_01_b1".into()),
        });
    }

    let resume = VerifiedResume {
        basics: Basics {
            name: "Taylor Brooks".into(),
            headline: Some("Systems & Security Engineer".into()),
            email: Some("taylor.brooks@example.com".into()),
            phone: Some("512-555-0199".into()),
            location: Some("Austin, TX".into()),
            ..Default::default()
        },
        headline: Some("Systems & Security Engineer".into()),
        summary: Some(GroundedText {
            text: "Infrastructure engineer delivering C# and Rust tooling saving $200k+ per year."
                .into(),
            source_ids: vec!["ref_02".into()],
        }),
        experience: vec![VerifiedExperience {
            id: "exp_01".into(),
            company: "Northstar Telemetry".into(),
            title: "Senior Systems Engineer".into(),
            location: Some("Austin, TX".into()),
            employment_type: Some("Full-time".into()),
            start_date: "Mar 2022".into(),
            end_date: None,
            is_current: true,
            bullets,
        }],
        projects: vec![],
        education: vec![EducationEntry {
            id: "edu_01".into(),
            institution: "University of Texas".into(),
            degree: "B.S.".into(),
            field: Some("Computer Science".into()),
            end_date: Some("Expected Dec 2026".into()),
            ..Default::default()
        }],
        certifications: vec![CertificationEntry {
            id: "cert_01".into(),
            name: "CompTIA Network+".into(),
            issuer: Some("CompTIA".into()),
            credential_id: Some("N10-009".into()),
            status: Some("Active".into()),
            ..Default::default()
        }],
        skills: vec![VerifiedSkillCategory {
            category: "Languages".into(),
            items: vec!["C#".into(), "Rust".into(), "SQL".into()],
        }],
        ..Default::default()
    };

    let cl = VerifiedCoverLetter {
        basics: resume.basics.clone(),
        company: "Acme Corp".into(),
        role: "Platform Engineer".into(),
        date: "2026-11-28".into(),
        greeting: "Dear Hiring Team,".into(),
        paragraphs: vec![
            GroundedText {
                text: "At Northstar Telemetry, I led C# and Rust platform work saving $200k+ annually."
                    .into(),
                source_ids: vec!["ref_02".into()],
            },
            GroundedText {
                text: "My N10-009 networking background pairs directly with low-latency service operations."
                    .into(),
                source_ids: vec!["ref_02".into()],
            },
        ],
        signoff: "Sincerely,\nTaylor Brooks".into(),
    };

    let resume_pdf = render_resume_pdf(&resume).unwrap();
    let cover_pdf = render_cover_letter_pdf(&cl).unwrap();

    assert_eq!(resume_pdf.page_count, 1);
    assert_eq!(count_pdf_pages_lopdf(&resume_pdf.bytes).unwrap(), 1);
    assert_eq!(cover_pdf.page_count, 1);

    let resume_text = extract_pdf_text(&resume_pdf.bytes).unwrap();
    let cover_text = extract_pdf_text(&cover_pdf.bytes).unwrap();

    assert!(
        resume_text.contains("$200k+"),
        "expected '$200k+' in Resume PDF:\n{resume_text}"
    );
    assert!(
        resume_text.contains("C#"),
        "expected 'C#' in Resume PDF:\n{resume_text}"
    );
    assert!(
        resume_text.contains("N10-009"),
        "expected 'N10-009' in Resume PDF:\n{resume_text}"
    );
    assert!(
        cover_text.contains("$200k+"),
        "expected '$200k+' in Cover Letter PDF:\n{cover_text}"
    );

    for forbidden in [r"\$", "source_ids", "primary_source_id", "text:", "(\"ref_"] {
        assert!(
            !resume_text.contains(forbidden),
            "Resume PDF leaked forbidden '{forbidden}':\n{resume_text}"
        );
        assert!(
            !cover_text.contains(forbidden),
            "Cover Letter PDF leaked forbidden '{forbidden}':\n{cover_text}"
        );
    }
}

#[tokio::test]
async fn placeholder_vault_is_blocked_until_cleaned_and_live_pipeline_renders_clean_pdfs() {
    let dir = TempDir::new().unwrap();
    let paths = AppPaths::from_roots(&dir.path().join("app"), &dir.path().join("hist"));
    let vault = VaultStore::new(paths.clone());
    vault.ensure_sample_vault().unwrap();
    let db = Database::open(&paths.db_path).unwrap();

    // Seed dirty vault with old importer placeholders
    let mut dirty = MasterResume {
        basics: Basics {
            name: "Taylor Brooks".into(),
            email: Some("taylor@example.com".into()),
            ..Default::default()
        },
        experience: vec![ExperienceEntry {
            id: "exp_01".into(),
            company: "Imported Role (Verify Company)".into(),
            title: "Imported Title (Verify Role)".into(),
            start_date: "YYYY-MM - Present".into(),
            bullets: vec![BulletItem {
                id: "exp_01_b1".into(),
                text: "Built C# tools saving $200k+.".into(),
                tags: vec![],
            }],
            ..Default::default()
        }],
        education: vec![EducationEntry {
            id: "edu_01".into(),
            institution: "Verify Degree".into(),
            degree: "B.S.".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert!(detect_placeholders(&dirty).len() >= 4);
    vault.save_master_resume(&dirty).unwrap();

    let mock_ok = MockLlmProvider::with_responses(vec!["{}".into()]);
    let split = ModelSplit {
        primary_model: "mock-model".into(),
        fast_model: None,
    };
    let blocked = run_auto_generate(
        &mock_ok,
        &db,
        &vault,
        GenerationRequest {
            company: "Acme",
            role: "Rust Engineer",
            job_url: None,
            jd_text: "Need C# and Rust",
            selected_ref_ids: &[],
            model_split: &split,
            voice_config: &VoiceConfig::default(),
            manual_override: false,
        },
    )
    .await;
    assert!(
        blocked.is_err(),
        "generation should block when master_resume.yaml contains placeholders"
    );

    // Replace placeholders with clean real entries + save ref_02
    dirty.experience[0].company = "Northstar Telemetry".into();
    dirty.experience[0].title = "Systems Engineer".into();
    dirty.experience[0].start_date = "May 2023".into();
    dirty.experience[0].is_current = true;
    dirty.education[0].institution = "Texas A&M University".into();
    dirty.skills = vec![SkillCategory {
        id: "skill_01".into(),
        category: "Languages".into(),
        items: vec!["C#".into(), "Rust".into()],
    }];
    assign_canonical_ids(&mut dirty);
    assert!(detect_placeholders(&dirty).is_empty());
    vault.save_master_resume(&dirty).unwrap();

    db.upsert_reference_doc(&ReferenceDoc {
        id: "ref_02".into(),
        title: "Achievements".into(),
        filename: "achievements.md".into(),
        source_type: "markdown".into(),
        content: "Led C# migration saving $200k+ annually.".into(),
        word_count: 6,
        tags: vec![],
        created_at: "2026-01-01".into(),
        updated_at: "2026-01-01".into(),
    })
    .unwrap();

    let score = serde_json::json!({
        "hard_skills": 34,
        "experience_relevance": 25,
        "impact_specificity": 13,
        "preferred_domain": 12,
        "total": 84,
        "matched_requirements": ["C#", "Rust"],
        "partial_matches": [],
        "missing_requirements": [],
        "verdict": "Strong fit"
    });
    let llm_resp = serde_json::json!({
        "before_score": score,
        "after_score": score,
        "resume": {
            "headline": "Systems Engineer",
            "summary": {
                "text": "Engineer building C# tooling saving $200k+.",
                "source_ids": ["ref_02"]
            },
            "experience": [{
                "exp_id": "exp_01",
                "bullets": [{
                    "text": "Led C# service migration saving $200k+ annually.",
                    "source_ids": ["exp_01_b1", "ref_02"],
                    "primary_source_id": "ref_02"
                }]
            }],
            "projects": [],
            "education": [{ "edu_id": "edu_01" }],
            "certifications": [],
            "skills": [{
                "category": "Languages",
                "items": [
                    { "name": "C#", "source_ids": ["skill_01"] },
                    { "name": "Rust", "source_ids": ["skill_01"] }
                ]
            }]
        },
        "cover_letter": {
            "greeting": "Hello Hiring Team,",
            "paragraphs": [{
                "text": "At Northstar Telemetry, I led a C# migration saving $200k+ annually.",
                "source_ids": ["ref_02"]
            }],
            "signoff": "Sincerely,\nTaylor Brooks"
        }
    });

    let llm = MockLlmProvider::with_responses(vec![llm_resp.to_string()]);
    let res = run_auto_generate(
        &llm,
        &db,
        &vault,
        GenerationRequest {
            company: "Acme",
            role: "Platform Engineer",
            job_url: None,
            jd_text: "C# and Rust experience required",
            selected_ref_ids: &["ref_02".into()],
            model_split: &split,
            voice_config: &VoiceConfig::default(),
            manual_override: false,
        },
    )
    .await
    .unwrap();

    let r_bytes = res.resume_pdf.unwrap().bytes;
    let cl_bytes = res.cover_letter_pdf.unwrap().bytes;
    let r_text = extract_pdf_text(&r_bytes).unwrap();
    let cl_text = extract_pdf_text(&cl_bytes).unwrap();

    assert!(r_text.contains("$200k+"), "resume missing $200k+:\n{r_text}");
    assert!(r_text.contains("C#"), "resume missing C#:\n{r_text}");
    assert!(cl_text.contains("$200k+"), "cover letter missing $200k+:\n{cl_text}");
    for forbidden in [r"\$", "source_ids", "primary_source_id", "text:", "(\"ref_"] {
        assert!(!r_text.contains(forbidden), "resume leaked {forbidden}");
        assert!(!cl_text.contains(forbidden), "cover leaked {forbidden}");
    }
}
