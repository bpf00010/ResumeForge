use std::collections::HashMap;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use forge_core::llm::{ModelSplit, ProviderKind};
use forge_core::pipeline::{
    GenerationOptions, GenerationRequest, QaGapAnalysisResult, QaUserAnswer, ResumeReviewResult,
    TailoredBundleResult, export_verified_pdfs_with_options, run_auto_generate_with_options,
    run_qa_gap_analysis_with_temp, run_qa_synthesize_with_options, run_resume_review_with_temp,
};
use forge_core::settings::AppSettings;
use forge_core::vault::{GroundingContext, QaAnswerSource};
use forge_core::verify::entity_lock::{VerifiedCoverLetter, VerifiedResume};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};

use crate::error::{AppError, AppResult};
use crate::state::AppState;

pub const PROGRESS_EVENT: &str = "forge://progress";

#[derive(Debug, Clone, Serialize)]
pub struct ProgressPayload {
    pub stage: String,
    pub detail: String,
}

#[derive(Debug, Deserialize)]
pub struct AutoRunInput {
    pub company: String,
    pub role: String,
    pub job_url: Option<String>,
    pub jd_text: String,
    #[serde(default)]
    pub selected_ref_ids: Vec<String>,
    pub provider: String,
    pub primary_model: String,
    pub fast_model: Option<String>,
    #[serde(default)]
    pub manual_override: bool,
}

#[derive(Debug, Deserialize)]
pub struct QaPass1Input {
    pub company: String,
    pub role: String,
    pub jd_text: String,
    #[serde(default)]
    pub selected_ref_ids: Vec<String>,
    pub provider: String,
    pub primary_model: String,
    pub fast_model: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct QaPass2Input {
    pub company: String,
    pub role: String,
    pub job_url: Option<String>,
    pub jd_text: String,
    #[serde(default)]
    pub selected_ref_ids: Vec<String>,
    pub provider: String,
    pub primary_model: String,
    pub fast_model: Option<String>,
    pub answers: Vec<QaUserAnswer>,
    #[serde(default)]
    pub manual_override: bool,
}

#[derive(Debug, Deserialize)]
pub struct ReviewInput {
    pub company: Option<String>,
    pub role: Option<String>,
    pub jd_text: Option<String>,
    #[serde(default)]
    pub selected_ref_ids: Vec<String>,
    pub provider: String,
    pub primary_model: String,
    pub fast_model: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct WorkspaceRunResult {
    pub bundle: TailoredBundleResult,
    pub resume_pdf_base64: Option<String>,
    pub cover_letter_pdf_base64: Option<String>,
    pub source_texts: HashMap<String, String>,
}

#[derive(Debug, Serialize)]
pub struct PdfOverrideExportResult {
    pub resume_pdf_base64: String,
    pub resume_page_count: usize,
    pub resume_exceeds_one_page: bool,
    pub cover_letter_pdf_base64: String,
    pub cover_letter_page_count: usize,
}

fn emit_progress(app: &AppHandle, stage: &str, detail: &str) {
    let _ = app.emit(
        PROGRESS_EVENT,
        ProgressPayload {
            stage: stage.to_string(),
            detail: detail.to_string(),
        },
    );
}

fn validate_non_empty(val: &str, field: &str) -> AppResult<()> {
    if val.trim().is_empty() {
        return Err(AppError::Validation(format!("{field} is required")));
    }
    Ok(())
}

fn collect_source_texts(
    state: &AppState,
    settings: &AppSettings,
    selected_ref_ids: &[String],
    qa_answers: Vec<QaAnswerSource>,
) -> AppResult<HashMap<String, String>> {
    let vault = state.active_vault(settings)?;
    let master_resume = vault.load_master_resume()?;
    let user_bio = vault.load_user_bio()?;
    let reference_docs = if selected_ref_ids.is_empty() {
        state.db.list_reference_docs()?
    } else {
        state.db.get_reference_docs_by_ids(selected_ref_ids)?
    };
    let ctx = GroundingContext {
        master_resume,
        user_bio,
        reference_docs,
        qa_answers,
    };
    Ok(ctx.source_text_map())
}

#[tauri::command]
pub async fn workspace_run_auto(
    app: AppHandle,
    state: State<'_, AppState>,
    input: AutoRunInput,
) -> AppResult<WorkspaceRunResult> {
    validate_non_empty(&input.company, "Company")?;
    validate_non_empty(&input.role, "Job Title")?;
    validate_non_empty(&input.jd_text, "Job Description")?;
    validate_non_empty(&input.primary_model, "Primary Model")?;

    let settings = state.load_settings()?;
    let vault = state.active_vault(&settings)?;
    let kind = ProviderKind::parse(&input.provider)?;
    let provider = state.build_provider(kind, None)?;
    let split = ModelSplit {
        primary_model: input.primary_model.clone(),
        fast_model: input.fast_model.clone(),
    };
    let voice_cfg = settings.guardrails.to_voice_config();
    let gen_opts = GenerationOptions::from(&settings);

    emit_progress(
        &app,
        "running",
        &format!("Tailoring via {} ({})...", kind.as_str(), split.primary_model),
    );
    let bundle = run_auto_generate_with_options(
        provider.as_ref(),
        &state.db,
        &vault,
        GenerationRequest {
            company: input.company.trim(),
            role: input.role.trim(),
            job_url: input.job_url.as_deref(),
            jd_text: &input.jd_text,
            selected_ref_ids: &input.selected_ref_ids,
            model_split: &split,
            voice_config: &voice_cfg,
            manual_override: input.manual_override,
        },
        &gen_opts,
    )
    .await?;

    emit_progress(&app, "verifying", "Collecting provenance and PDF output...");
    let resume_pdf_base64 = bundle
        .resume_pdf
        .as_ref()
        .map(|p| BASE64_STANDARD.encode(&p.bytes));
    let cover_letter_pdf_base64 = bundle
        .cover_letter_pdf
        .as_ref()
        .map(|p| BASE64_STANDARD.encode(&p.bytes));
    let source_texts = collect_source_texts(&state, &settings, &input.selected_ref_ids, vec![])?;

    emit_progress(&app, "done", "Completed");
    Ok(WorkspaceRunResult {
        bundle,
        resume_pdf_base64,
        cover_letter_pdf_base64,
        source_texts,
    })
}

#[tauri::command]
pub async fn workspace_run_qa_pass1(
    app: AppHandle,
    state: State<'_, AppState>,
    input: QaPass1Input,
) -> AppResult<QaGapAnalysisResult> {
    validate_non_empty(&input.company, "Company")?;
    validate_non_empty(&input.role, "Job Title")?;
    validate_non_empty(&input.jd_text, "Job Description")?;
    validate_non_empty(&input.primary_model, "Model")?;

    let settings = state.load_settings()?;
    let vault = state.active_vault(&settings)?;
    let kind = ProviderKind::parse(&input.provider)?;
    let provider = state.build_provider(kind, None)?;
    let split = ModelSplit {
        primary_model: input.primary_model,
        fast_model: input.fast_model,
    };

    emit_progress(
        &app,
        "gap_analysis",
        &format!("Pass 1 Gap Analysis via {} ({})...", kind.as_str(), split.fast_or_primary()),
    );
    let res = run_qa_gap_analysis_with_temp(
        provider.as_ref(),
        &state.db,
        &vault,
        input.company.trim(),
        input.role.trim(),
        &input.jd_text,
        &input.selected_ref_ids,
        &split,
        settings.guardrails.temperature_scoring,
    )
    .await?;
    emit_progress(&app, "ready_qa", "Gap questions ready");
    Ok(res)
}

#[tauri::command]
pub async fn workspace_run_qa_pass2(
    app: AppHandle,
    state: State<'_, AppState>,
    input: QaPass2Input,
) -> AppResult<WorkspaceRunResult> {
    validate_non_empty(&input.company, "Company")?;
    validate_non_empty(&input.role, "Job Title")?;
    validate_non_empty(&input.jd_text, "Job Description")?;
    validate_non_empty(&input.primary_model, "Primary Model")?;

    let settings = state.load_settings()?;
    let vault = state.active_vault(&settings)?;
    let kind = ProviderKind::parse(&input.provider)?;
    let provider = state.build_provider(kind, None)?;
    let split = ModelSplit {
        primary_model: input.primary_model,
        fast_model: input.fast_model,
    };
    let voice_cfg = settings.guardrails.to_voice_config();
    let gen_opts = GenerationOptions::from(&settings);

    emit_progress(
        &app,
        "synthesizing",
        &format!("Pass 2 Synthesis via {} ({})...", kind.as_str(), split.primary_model),
    );
    let bundle = run_qa_synthesize_with_options(
        provider.as_ref(),
        &state.db,
        &vault,
        &input.answers,
        GenerationRequest {
            company: input.company.trim(),
            role: input.role.trim(),
            job_url: input.job_url.as_deref(),
            jd_text: &input.jd_text,
            selected_ref_ids: &input.selected_ref_ids,
            model_split: &split,
            voice_config: &voice_cfg,
            manual_override: input.manual_override,
        },
        &gen_opts,
    )
    .await?;

    let qa_sources: Vec<QaAnswerSource> = input
        .answers
        .iter()
        .filter(|a| !a.skipped && !a.answer_text.trim().is_empty())
        .map(|a| QaAnswerSource {
            id: a.question_id.clone(),
            question: a.question_text.clone(),
            answer: a.answer_text.clone(),
        })
        .collect();

    let resume_pdf_base64 = bundle
        .resume_pdf
        .as_ref()
        .map(|p| BASE64_STANDARD.encode(&p.bytes));
    let cover_letter_pdf_base64 = bundle
        .cover_letter_pdf
        .as_ref()
        .map(|p| BASE64_STANDARD.encode(&p.bytes));
    let source_texts = collect_source_texts(&state, &settings, &[], qa_sources)?;

    emit_progress(&app, "done", "Completed");
    Ok(WorkspaceRunResult {
        bundle,
        resume_pdf_base64,
        cover_letter_pdf_base64,
        source_texts,
    })
}

#[tauri::command]
pub async fn workspace_run_review(
    app: AppHandle,
    state: State<'_, AppState>,
    input: ReviewInput,
) -> AppResult<ResumeReviewResult> {
    validate_non_empty(&input.primary_model, "Model")?;
    let settings = state.load_settings()?;
    let vault = state.active_vault(&settings)?;
    let kind = ProviderKind::parse(&input.provider)?;
    let provider = state.build_provider(kind, None)?;
    let split = ModelSplit {
        primary_model: input.primary_model,
        fast_model: input.fast_model,
    };

    emit_progress(
        &app,
        "reviewing",
        &format!("Auditing via {} ({})...", kind.as_str(), split.fast_or_primary()),
    );
    let res = run_resume_review_with_temp(
        provider.as_ref(),
        &state.db,
        &vault,
        input.company.as_deref(),
        input.role.as_deref(),
        input.jd_text.as_deref(),
        &input.selected_ref_ids,
        &split,
        settings.guardrails.temperature_scoring,
    )
    .await?;
    emit_progress(&app, "done", "Review complete");
    Ok(res)
}

#[tauri::command]
pub async fn workspace_export_pdfs_override(
    state: State<'_, AppState>,
    resume: VerifiedResume,
    cover_letter: VerifiedCoverLetter,
    manual_override: bool,
) -> AppResult<PdfOverrideExportResult> {
    let settings = state.load_settings()?;
    let (r_pdf, cl_pdf) =
        export_verified_pdfs_with_options(&resume, &cover_letter, manual_override, &settings.pdf)?;
    Ok(PdfOverrideExportResult {
        resume_pdf_base64: BASE64_STANDARD.encode(&r_pdf.bytes),
        resume_page_count: r_pdf.page_count,
        resume_exceeds_one_page: r_pdf.exceeds_one_page,
        cover_letter_pdf_base64: BASE64_STANDARD.encode(&cl_pdf.bytes),
        cover_letter_page_count: cl_pdf.page_count,
    })
}
