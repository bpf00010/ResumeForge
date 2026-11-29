use std::fs;
use std::path::{Path, PathBuf};

use chrono::{Datelike, Local, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::db::Database;
use crate::db::repo::{ApplicationRecord, ApplicationStatus, QaSessionRecord};
use crate::error::{ForgeError, Result};
use crate::llm::prompts::{
    SYSTEM_STYLE_RULES, build_auto_generate_prompt, build_qa_gap_analysis_prompt,
    build_repair_prompt, build_review_prompt,
};
use crate::llm::tolerant::{
    deserialize_lenient_string, deserialize_null_default, deserialize_string_or_vec,
};
use crate::llm::{CompletionRequest, LlmProvider, ModelSplit, complete_json_with_diagnostics};
use crate::render::{RenderedPdf, render_cover_letter_pdf, render_resume_with_options};
use crate::scoring::MatchScore;
use crate::settings::{AppSettings, PdfRenderOptions};
use crate::vault::{
    GroundingContext, QaAnswerSource, ReferenceDoc, VaultStore, atomic_write, detect_placeholders,
    sanitize_filename,
};
use crate::verify::entity_lock::{
    TailoredCoverLetterDraft, TailoredResumeDraft, VerifiedCoverLetter, VerifiedResume,
};
use crate::verify::voice::VoiceConfig;
use crate::verify::{VerificationReport, verify_and_assemble};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GenerationLlmPayload {
    pub before_score: MatchScore,
    pub after_score: MatchScore,
    pub resume: TailoredResumeDraft,
    pub cover_letter: TailoredCoverLetterDraft,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QaQuestion {
    #[serde(default, deserialize_with = "deserialize_lenient_string")]
    pub id: String,
    #[serde(default, deserialize_with = "deserialize_lenient_string")]
    pub question: String,
    /// Strict classification: FACT | ESTIMATE | UNKNOWN
    #[serde(default, deserialize_with = "deserialize_lenient_string")]
    pub classification: String,
    #[serde(default, deserialize_with = "deserialize_lenient_string")]
    pub target_gap: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QaGapAnalysisResult {
    pub before_score: MatchScore,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub questions: Vec<QaQuestion>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QaUserAnswer {
    pub question_id: String,
    pub question_text: String,
    pub classification: String,
    pub target_gap: String,
    pub answer_text: String,
    pub skipped: bool,
    pub save_to_reference_vault: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BulletDiagnostic {
    #[serde(default, deserialize_with = "deserialize_lenient_string")]
    pub bullet_id: String,
    #[serde(default, deserialize_with = "deserialize_lenient_string")]
    pub original_text: String,
    #[serde(default, deserialize_with = "deserialize_lenient_string")]
    pub issue: String,
    #[serde(default, deserialize_with = "deserialize_string_or_vec")]
    pub rewrite_options: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionableFix {
    #[serde(default, deserialize_with = "deserialize_lenient_string")]
    pub title: String,
    #[serde(default, deserialize_with = "deserialize_lenient_string")]
    pub rationale: String,
    #[serde(default, deserialize_with = "deserialize_lenient_string")]
    pub gap_question: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResumeReviewResult {
    #[serde(default)]
    pub match_score: Option<MatchScore>,
    #[serde(default, deserialize_with = "deserialize_lenient_string")]
    pub strength_summary: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub bullet_diagnostics: Vec<BulletDiagnostic>,
    #[serde(default, deserialize_with = "deserialize_string_or_vec")]
    pub missing_requirements: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub top_5_fixes: Vec<ActionableFix>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TailoredBundleResult {
    pub application_id: String,
    pub before_score: MatchScore,
    pub after_score: MatchScore,
    pub resume: VerifiedResume,
    pub cover_letter: VerifiedCoverLetter,
    pub cover_letter_markdown: String,
    pub verification: VerificationReport,
    pub resume_pdf: Option<RenderedPdfInfo>,
    pub cover_letter_pdf: Option<RenderedPdfInfo>,
    pub folder_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderedPdfInfo {
    pub page_count: usize,
    pub exceeds_one_page: bool,
    pub compact_applied: bool,
    pub warnings: Vec<String>,
    #[serde(skip_serializing)]
    pub bytes: Vec<u8>,
}

impl From<RenderedPdf> for RenderedPdfInfo {
    fn from(p: RenderedPdf) -> Self {
        Self {
            page_count: p.page_count,
            exceeds_one_page: p.exceeds_one_page,
            compact_applied: p.compact_applied,
            warnings: p.warnings,
            bytes: p.bytes,
        }
    }
}

#[derive(Debug, Clone)]
pub struct GenerationOptions {
    pub temperature_scoring: f32,
    pub temperature_writing: f32,
    pub max_repair_retries: usize,
    pub strict_enforcement: bool,
    pub pdf_options: PdfRenderOptions,
}

impl Default for GenerationOptions {
    fn default() -> Self {
        Self {
            temperature_scoring: 0.1,
            temperature_writing: 0.2,
            max_repair_retries: 1,
            strict_enforcement: true,
            pdf_options: PdfRenderOptions::default(),
        }
    }
}

impl From<&AppSettings> for GenerationOptions {
    fn from(s: &AppSettings) -> Self {
        Self {
            temperature_scoring: s.guardrails.temperature_scoring,
            temperature_writing: s.guardrails.temperature_writing,
            max_repair_retries: s.guardrails.max_repair_retries,
            strict_enforcement: s.guardrails.strict_enforcement,
            pdf_options: s.pdf.clone(),
        }
    }
}

pub struct GenerationRequest<'a> {
    pub company: &'a str,
    pub role: &'a str,
    pub job_url: Option<&'a str>,
    pub jd_text: &'a str,
    pub selected_ref_ids: &'a [String],
    pub model_split: &'a ModelSplit,
    pub voice_config: &'a VoiceConfig,
    pub manual_override: bool,
}

/// Mode A — Auto Generate: score, tailor, verify (with at most 1 auto-repair loop), render PDFs
/// if passed or `manual_override == true`, and persist to SQLite + History folder.
pub async fn run_auto_generate(
    provider: &dyn LlmProvider,
    db: &Database,
    vault: &VaultStore,
    req: GenerationRequest<'_>,
) -> Result<TailoredBundleResult> {
    run_auto_generate_with_options(provider, db, vault, req, &GenerationOptions::default()).await
}

pub async fn run_auto_generate_with_options(
    provider: &dyn LlmProvider,
    db: &Database,
    vault: &VaultStore,
    req: GenerationRequest<'_>,
    opts: &GenerationOptions,
) -> Result<TailoredBundleResult> {
    let ctx = load_grounding_context(db, vault, req.selected_ref_ids, vec![])?;
    let prompt = build_auto_generate_prompt(&ctx, req.company, req.role, req.jd_text);
    execute_grounded_generation(provider, db, vault, &ctx, &prompt, "auto", vec![], req, opts).await
}

/// Mode B Pass 1 — Gap Analysis: identify 3-6 concrete non-fluffy questions using fast model.
pub async fn run_qa_gap_analysis(
    provider: &dyn LlmProvider,
    db: &Database,
    vault: &VaultStore,
    company: &str,
    role: &str,
    jd_text: &str,
    selected_ref_ids: &[String],
    model_split: &ModelSplit,
) -> Result<QaGapAnalysisResult> {
    run_qa_gap_analysis_with_temp(
        provider,
        db,
        vault,
        company,
        role,
        jd_text,
        selected_ref_ids,
        model_split,
        0.1,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn run_qa_gap_analysis_with_temp(
    provider: &dyn LlmProvider,
    db: &Database,
    vault: &VaultStore,
    company: &str,
    role: &str,
    jd_text: &str,
    selected_ref_ids: &[String],
    model_split: &ModelSplit,
    temperature_scoring: f32,
) -> Result<QaGapAnalysisResult> {
    let ctx = load_grounding_context(db, vault, selected_ref_ids, vec![])?;
    let user_prompt = build_qa_gap_analysis_prompt(&ctx, company, role, jd_text);
    let log_path = vault.paths().last_llm_error_log_path();
    let mut parsed: QaGapAnalysisResult = complete_json_with_diagnostics(
        provider,
        &CompletionRequest {
            model: model_split.fast_or_primary().to_string(),
            system_prompt: SYSTEM_STYLE_RULES.to_string(),
            user_prompt,
            temperature: Some(temperature_scoring),
            max_tokens: Some(2500),
            json_schema: None,
            schema_name: Some("qa_gap_analysis".into()),
        },
        "mode_b_gap_analysis",
        "{ before_score: { hard_skills (0-40), experience_relevance (0-30), impact_specificity (0-15), preferred_domain (0-15), total, matched_requirements, partial_matches, missing_requirements, verdict }, questions: [{ id, question, classification, target_gap }] }",
        Some(&log_path),
    )
    .await?;
    parsed.before_score = parsed.before_score.normalize_and_validate()?;
    Ok(parsed)
}

/// Mode B Pass 2 — Grounded Synthesis using Vault + verified Q&A answers.
/// Answers marked `save_to_reference_vault` are permanently saved as `ref_*` docs.
pub async fn run_qa_synthesize(
    provider: &dyn LlmProvider,
    db: &Database,
    vault: &VaultStore,
    answers: &[QaUserAnswer],
    req: GenerationRequest<'_>,
) -> Result<TailoredBundleResult> {
    run_qa_synthesize_with_options(provider, db, vault, answers, req, &GenerationOptions::default()).await
}

pub async fn run_qa_synthesize_with_options(
    provider: &dyn LlmProvider,
    db: &Database,
    vault: &VaultStore,
    answers: &[QaUserAnswer],
    req: GenerationRequest<'_>,
    opts: &GenerationOptions,
) -> Result<TailoredBundleResult> {
    let now = Utc::now().to_rfc3339();
    let mut qa_sources = Vec::new();
    let mut qa_records = Vec::new();
    let mut extra_ref_ids = req.selected_ref_ids.to_vec();

    for ans in answers {
        let mut saved_ref_id = None;
        if !ans.skipped && !ans.answer_text.trim().is_empty() {
            qa_sources.push(QaAnswerSource {
                id: ans.question_id.clone(),
                question: ans.question_text.clone(),
                answer: ans.answer_text.clone(),
            });

            if ans.save_to_reference_vault {
                let ref_id = db.next_reference_doc_id()?;
                let content = format!(
                    "# Q&A Fact ({} - {})\n\n**Question:** {}\n\n**Answer:** {}\n",
                    req.company, req.role, ans.question_text, ans.answer_text
                );
                let word_count = content.split_whitespace().count();
                let doc = ReferenceDoc {
                    id: ref_id.clone(),
                    title: format!("Q&A: {}", ans.target_gap),
                    filename: format!("{}.md", sanitize_filename(&ans.target_gap)),
                    source_type: "qa_answer".into(),
                    content,
                    word_count,
                    tags: vec!["qa".into(), req.company.to_string()],
                    created_at: now.clone(),
                    updated_at: now.clone(),
                };
                db.upsert_reference_doc(&doc)?;
                vault.mirror_reference_doc(&doc)?;
                extra_ref_ids.push(ref_id.clone());
                saved_ref_id = Some(ref_id);
            }
        }

        qa_records.push(QaSessionRecord {
            id: Uuid::new_v4().to_string(),
            application_id: None,
            question_id: ans.question_id.clone(),
            question_text: ans.question_text.clone(),
            classification: ans.classification.clone(),
            target_gap: ans.target_gap.clone(),
            answer_text: if ans.skipped {
                None
            } else {
                Some(ans.answer_text.clone())
            },
            skipped: ans.skipped,
            saved_ref_id,
            created_at: now.clone(),
        });
    }

    let ctx = load_grounding_context(db, vault, &extra_ref_ids, qa_sources)?;
    let prompt = build_auto_generate_prompt(&ctx, req.company, req.role, req.jd_text);
    execute_grounded_generation(provider, db, vault, &ctx, &prompt, "qa", qa_records, req, opts).await
}

/// Mode C — Resume Review & Improvement (+ Match Score if JD provided).
pub async fn run_resume_review(
    provider: &dyn LlmProvider,
    db: &Database,
    vault: &VaultStore,
    company: Option<&str>,
    role: Option<&str>,
    jd_text: Option<&str>,
    selected_ref_ids: &[String],
    model_split: &ModelSplit,
) -> Result<ResumeReviewResult> {
    run_resume_review_with_temp(
        provider,
        db,
        vault,
        company,
        role,
        jd_text,
        selected_ref_ids,
        model_split,
        0.1,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn run_resume_review_with_temp(
    provider: &dyn LlmProvider,
    db: &Database,
    vault: &VaultStore,
    company: Option<&str>,
    role: Option<&str>,
    jd_text: Option<&str>,
    selected_ref_ids: &[String],
    model_split: &ModelSplit,
    temperature_scoring: f32,
) -> Result<ResumeReviewResult> {
    let ctx = load_grounding_context(db, vault, selected_ref_ids, vec![])?;
    let user_prompt = build_review_prompt(&ctx, company, role, jd_text);
    let log_path = vault.paths().last_llm_error_log_path();
    let mut review: ResumeReviewResult = complete_json_with_diagnostics(
        provider,
        &CompletionRequest {
            model: model_split.fast_or_primary().to_string(),
            system_prompt: SYSTEM_STYLE_RULES.to_string(),
            user_prompt,
            temperature: Some(temperature_scoring),
            max_tokens: Some(3000),
            json_schema: None,
            schema_name: Some("resume_review".into()),
        },
        "mode_c_resume_review",
        "{ match_score: MatchScore|null, strength_summary, bullet_diagnostics: [{ bullet_id, original_text, issue, rewrite_options }], missing_requirements, top_5_fixes: [{ title, rationale, gap_question }] }",
        Some(&log_path),
    )
    .await?;
    if let Some(score) = review.match_score.take() {
        review.match_score = Some(score.normalize_and_validate()?);
    }

    // Persist Mode C review run to SQLite + History folder
    let today_str = Local::now().format("%Y-%m-%d").to_string();
    let comp = company
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Standalone");
    let rol = role
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Resume_Review");
    let jd = jd_text.unwrap_or("").trim();

    let dir = resolve_unique_history_dir(
        &vault.paths().history_dir,
        "YYYY-MM-DD_{company}_{role}",
        &today_str,
        comp,
        rol,
    )?;
    if !jd.is_empty() {
        atomic_write(&dir.join("job_description.txt"), jd.as_bytes())?;
    }
    let audit = serde_json::json!({
        "mode": "review",
        "company": comp,
        "role": rol,
        "date": today_str,
        "review": &review,
    });
    atomic_write(
        &dir.join("audit_metadata.json"),
        serde_json::to_string_pretty(&audit)?.as_bytes(),
    )?;

    let now = Utc::now().to_rfc3339();
    db.save_application(&ApplicationRecord {
        id: Uuid::new_v4().to_string(),
        company: comp.to_string(),
        role: rol.to_string(),
        job_url: None,
        status: ApplicationStatus::Draft,
        mode: "review".to_string(),
        provider: provider.kind().as_str().to_string(),
        model_primary: model_split.fast_or_primary().to_string(),
        model_fast: model_split.fast_model.clone(),
        jd_text: jd.to_string(),
        selected_ref_ids: selected_ref_ids.to_vec(),
        before_score: review.match_score.clone(),
        after_score: None,
        tailored_resume_json: None,
        cover_letter_md: None,
        verification_json: None,
        review_json: Some(serde_json::to_string(&review)?),
        diff_json: None,
        folder_path: Some(dir.to_string_lossy().to_string()),
        interview_notes: String::new(),
        created_at: now.clone(),
        updated_at: now,
    })?;

    Ok(review)
}

#[allow(clippy::too_many_arguments)]
async fn execute_grounded_generation(
    provider: &dyn LlmProvider,
    db: &Database,
    vault: &VaultStore,
    ctx: &GroundingContext,
    user_prompt: &str,
    mode: &str,
    mut qa_records: Vec<QaSessionRecord>,
    req: GenerationRequest<'_>,
    opts: &GenerationOptions,
) -> Result<TailoredBundleResult> {
    let placeholders = detect_placeholders(&ctx.master_resume);
    if !placeholders.is_empty() && !req.manual_override {
        return Err(ForgeError::Validation(format!(
            "Master Resume Vault contains unresolved placeholder entries ({}). Open Vault -> Replace / Re-Import Resume with AI before generating.",
            placeholders.join("; ")
        )));
    }

    let log_path = vault.paths().last_llm_error_log_path();
    let initial_payload: GenerationLlmPayload = complete_json_with_diagnostics(
        provider,
        &CompletionRequest {
            model: req.model_split.primary_model.clone(),
            system_prompt: SYSTEM_STYLE_RULES.to_string(),
            user_prompt: user_prompt.to_string(),
            temperature: Some(opts.temperature_writing),
            max_tokens: Some(4500),
            json_schema: None,
            schema_name: Some("tailored_application".into()),
        },
        &format!("mode_{mode}_tailored_application"),
        "{ before_score: MatchScore, after_score: MatchScore, resume: TailoredResumeDraft, cover_letter: TailoredCoverLetterDraft }",
        Some(&log_path),
    )
    .await?;

    let local_now = Local::now();
    let today_str = local_now.format("%Y-%m-%d").to_string();
    let cover_letter_date = format!("{} {}, {}", local_now.format("%B"), local_now.day(), local_now.year());
    let mut payload = initial_payload;
    let mut verified = verify_and_assemble(
        ctx,
        &payload.resume,
        &payload.cover_letter,
        req.company,
        req.role,
        &cover_letter_date,
        req.voice_config,
    );

    // Layer 5: Auto-Repair Loop
    let mut attempts = 0usize;
    while !verified.report.passed && attempts < opts.max_repair_retries {
        attempts += 1;
        let prev_json = serde_json::to_string_pretty(&payload)?;
        let repair_prompt = build_repair_prompt(&prev_json, &verified.report);
        if let Ok(repaired_payload) = complete_json_with_diagnostics::<GenerationLlmPayload>(
            provider,
            &CompletionRequest {
                model: req.model_split.primary_model.clone(),
                system_prompt: SYSTEM_STYLE_RULES.to_string(),
                user_prompt: repair_prompt,
                temperature: Some(0.1),
                max_tokens: Some(4500),
                json_schema: None,
                schema_name: Some("tailored_application_repair".into()),
            },
            &format!("mode_{mode}_repair"),
            "{ before_score: MatchScore, after_score: MatchScore, resume: TailoredResumeDraft, cover_letter: TailoredCoverLetterDraft }",
            Some(&log_path),
        )
        .await
        {
            payload = repaired_payload;
            verified = verify_and_assemble(
                ctx,
                &payload.resume,
                &payload.cover_letter,
                req.company,
                req.role,
                &cover_letter_date,
                req.voice_config,
            );
        }
        verified.report.repair_attempted = true;
    }

    let mut before_score = payload.before_score.normalize_and_validate()?;
    let mut after_score = payload.after_score.normalize_and_validate()?;
    for missing_skill in &verified.report.routed_missing_skills {
        if !after_score
            .missing_requirements
            .iter()
            .any(|m| m.eq_ignore_ascii_case(missing_skill))
        {
            after_score.missing_requirements.push(missing_skill.clone());
        }
        if !before_score
            .missing_requirements
            .iter()
            .any(|m| m.eq_ignore_ascii_case(missing_skill))
        {
            before_score.missing_requirements.push(missing_skill.clone());
        }
    }

    let can_export = verified.report.passed || req.manual_override || !opts.strict_enforcement;
    let (resume_pdf, cover_letter_pdf): (Option<RenderedPdfInfo>, Option<RenderedPdfInfo>) =
        if can_export {
            let (r_pdf, cl_pdf) = export_verified_pdfs_with_options(
                &verified.resume,
                &verified.cover_letter,
                true,
                &opts.pdf_options,
            )?;
            (Some(RenderedPdfInfo::from(r_pdf)), Some(RenderedPdfInfo::from(cl_pdf)))
        } else {
            (None, None)
        };

    let app_id = Uuid::new_v4().to_string();
    let cover_letter_markdown = verified.cover_letter.to_markdown();

    let folder_path = if let (Some(r_pdf), Some(cl_pdf)) = (&resume_pdf, &cover_letter_pdf) {
        let dir = write_history_folder(
            &vault.paths().history_dir,
            &opts.pdf_options.folder_template,
            &today_str,
            req.company,
            req.role,
            req.jd_text,
            &before_score,
            &after_score,
            &verified.resume,
            &cover_letter_markdown,
            &verified.report,
            &qa_records,
            &r_pdf.bytes,
            &cl_pdf.bytes,
        )?;
        Some(dir.to_string_lossy().to_string())
    } else {
        None
    };

    let now = Utc::now().to_rfc3339();
    let record = ApplicationRecord {
        id: app_id.clone(),
        company: req.company.to_string(),
        role: req.role.to_string(),
        job_url: req.job_url.map(ToString::to_string),
        status: ApplicationStatus::Draft,
        mode: mode.to_string(),
        provider: provider.kind().as_str().to_string(),
        model_primary: req.model_split.primary_model.clone(),
        model_fast: req.model_split.fast_model.clone(),
        jd_text: req.jd_text.to_string(),
        selected_ref_ids: req.selected_ref_ids.to_vec(),
        before_score: Some(before_score.clone()),
        after_score: Some(after_score.clone()),
        tailored_resume_json: Some(serde_json::to_string(&verified.resume)?),
        cover_letter_md: Some(cover_letter_markdown.clone()),
        verification_json: Some(serde_json::to_string(&verified.report)?),
        review_json: None,
        diff_json: Some(serde_json::to_string(&verified.report.bullet_diffs)?),
        folder_path: folder_path.clone(),
        interview_notes: String::new(),
        created_at: now.clone(),
        updated_at: now,
    };
    db.save_application(&record)?;

    if !qa_records.is_empty() {
        for rec in &mut qa_records {
            rec.application_id = Some(app_id.clone());
        }
        db.save_qa_sessions(&qa_records)?;
    }

    Ok(TailoredBundleResult {
        application_id: app_id,
        before_score,
        after_score,
        resume: verified.resume,
        cover_letter: verified.cover_letter,
        cover_letter_markdown,
        verification: verified.report,
        resume_pdf,
        cover_letter_pdf,
        folder_path,
    })
}

/// Gate PDF rendering: blocks export when verification errors remain unless `allow_export == true`.
pub fn export_verified_pdfs(
    resume: &VerifiedResume,
    cover_letter: &VerifiedCoverLetter,
    allow_export: bool,
) -> Result<(RenderedPdf, RenderedPdf)> {
    export_verified_pdfs_with_options(resume, cover_letter, allow_export, &PdfRenderOptions::default())
}

pub fn export_verified_pdfs_with_options(
    resume: &VerifiedResume,
    cover_letter: &VerifiedCoverLetter,
    allow_export: bool,
    pdf_options: &PdfRenderOptions,
) -> Result<(RenderedPdf, RenderedPdf)> {
    if !allow_export {
        return Err(ForgeError::Validation(
            "PDF export blocked: unresolved verification errors require explicit manual override"
                .into(),
        ));
    }
    let resume_pdf = render_resume_with_options(resume, pdf_options)?;
    let cover_pdf = render_cover_letter_pdf(cover_letter)?;
    Ok((resume_pdf, cover_pdf))
}

fn load_grounding_context(
    db: &Database,
    vault: &VaultStore,
    selected_ref_ids: &[String],
    qa_answers: Vec<QaAnswerSource>,
) -> Result<GroundingContext> {
    let master_resume = vault.load_master_resume()?;
    let user_bio = vault.load_user_bio()?;
    let reference_docs = db.get_reference_docs_by_ids(selected_ref_ids)?;
    Ok(GroundingContext {
        master_resume,
        user_bio,
        reference_docs,
        qa_answers,
    })
}

fn resolve_unique_history_dir(
    history_root: &Path,
    folder_template: &str,
    date_str: &str,
    company: &str,
    role: &str,
) -> Result<PathBuf> {
    let safe_company = sanitize_filename(company);
    let safe_role = sanitize_filename(role);
    let templated = folder_template
        .replace("YYYY-MM-DD", date_str)
        .replace("{date}", date_str)
        .replace("{company}", &safe_company)
        .replace("{role}", &safe_role);
    let fallback_name = format!("{date_str}_{safe_company}_{safe_role}");
    let base_name = sanitize_filename(if templated.trim().is_empty() {
        &fallback_name
    } else {
        &templated
    });

    let mut candidate = history_root.join(&base_name);
    let mut suffix = 2usize;
    while candidate.exists() {
        candidate = history_root.join(format!("{base_name}_{suffix}"));
        suffix += 1;
    }
    fs::create_dir_all(&candidate)?;
    Ok(candidate)
}

#[allow(clippy::too_many_arguments)]
fn write_history_folder(
    history_root: &Path,
    folder_template: &str,
    date_str: &str,
    company: &str,
    role: &str,
    jd_text: &str,
    before_score: &MatchScore,
    after_score: &MatchScore,
    resume: &VerifiedResume,
    cover_letter_md: &str,
    verification: &VerificationReport,
    qa_records: &[QaSessionRecord],
    resume_pdf_bytes: &[u8],
    cover_pdf_bytes: &[u8],
) -> Result<PathBuf> {
    let safe_company = sanitize_filename(company);
    let safe_role = sanitize_filename(role);
    let dir = resolve_unique_history_dir(history_root, folder_template, date_str, company, role)?;

    let resume_pdf_path = dir.join(format!("Resume_{safe_company}_{safe_role}.pdf"));
    let cover_pdf_path = dir.join(format!("CoverLetter_{safe_company}_{safe_role}.pdf"));
    atomic_write(&resume_pdf_path, resume_pdf_bytes)?;
    atomic_write(&cover_pdf_path, cover_pdf_bytes)?;
    atomic_write(&dir.join("resume.yaml"), serde_yaml::to_string(resume)?.as_bytes())?;
    atomic_write(&dir.join("cover_letter.md"), cover_letter_md.as_bytes())?;
    atomic_write(&dir.join("job_description.txt"), jd_text.as_bytes())?;

    let metadata = serde_json::json!({
        "company": company,
        "role": role,
        "date": date_str,
        "before_score": before_score,
        "after_score": after_score,
        "keyword_coverage": {
            "matched": after_score.matched_requirements,
            "partial": after_score.partial_matches,
            "missing": after_score.missing_requirements,
        },
        "resume": resume,
        "verification": verification,
        "qa_transcript": qa_records,
    });
    atomic_write(
        &dir.join("audit_metadata.json"),
        serde_json::to_string_pretty(&metadata)?.as_bytes(),
    )?;

    Ok(dir)
}
