use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use forge_core::db::repo::{
    ApplicationFilter, ApplicationRecord, ApplicationStatus, QaSessionRecord,
};
use forge_core::pipeline::ResumeReviewResult;
use forge_core::render::{count_pdf_pages_lopdf, render_resume_with_options};
use forge_core::vault::{GroundingContext, MasterResume, QaAnswerSource};
use forge_core::verify::VerificationReport;
use forge_core::verify::diff::BulletDiff;
use forge_core::verify::entity_lock::VerifiedResume;
use serde::Serialize;
use tauri::State;

use crate::error::AppResult;
use crate::state::AppState;

#[derive(Debug, Serialize)]
pub struct ApplicationDetail {
    pub record: ApplicationRecord,
    pub qa_sessions: Vec<QaSessionRecord>,
    pub verification: Option<VerificationReport>,
    pub bullet_diffs: Vec<BulletDiff>,
    pub review: Option<ResumeReviewResult>,
    pub resume: Option<VerifiedResume>,
    pub source_texts: HashMap<String, String>,
    pub resume_pdf_base64: Option<String>,
    pub resume_pdf_path: Option<String>,
    pub resume_page_count: Option<usize>,
    pub cover_letter_pdf_base64: Option<String>,
    pub cover_letter_pdf_path: Option<String>,
}

#[tauri::command]
pub async fn search_applications(
    state: State<'_, AppState>,
    filter: ApplicationFilter,
) -> AppResult<Vec<ApplicationRecord>> {
    Ok(state.db.search_applications(&filter)?)
}

#[tauri::command]
pub async fn get_application_detail(
    state: State<'_, AppState>,
    id: String,
) -> AppResult<ApplicationDetail> {
    let record = state.db.get_application(&id)?;
    let qa_sessions = state.db.list_qa_sessions(&id)?;
    let verification: Option<VerificationReport> = record
        .verification_json
        .as_deref()
        .and_then(|s| serde_json::from_str(s).ok());
    let bullet_diffs: Vec<BulletDiff> = record
        .diff_json
        .as_deref()
        .and_then(|s| serde_json::from_str(s).ok())
        .or_else(|| verification.as_ref().map(|v| v.bullet_diffs.clone()))
        .unwrap_or_default();
    let review: Option<ResumeReviewResult> = record
        .review_json
        .as_deref()
        .and_then(|s| serde_json::from_str(s).ok());
    let resume: Option<VerifiedResume> = record
        .tailored_resume_json
        .as_deref()
        .and_then(|s| serde_json::from_str(s).ok());

    let settings = state.load_settings()?;
    let vault = state.active_vault(&settings)?;
    let master_resume = if vault.is_vault_empty() {
        MasterResume::default()
    } else {
        vault.load_master_resume().unwrap_or_default()
    };
    let user_bio = vault.load_user_bio().unwrap_or_default();
    let reference_docs = state.db.list_reference_docs().unwrap_or_default();
    let qa_sources: Vec<QaAnswerSource> = qa_sessions
        .iter()
        .filter(|q| !q.skipped)
        .filter_map(|q| {
            q.answer_text.as_ref().map(|ans| QaAnswerSource {
                id: q.question_id.clone(),
                question: q.question_text.clone(),
                answer: ans.clone(),
            })
        })
        .collect();
    let source_texts = GroundingContext {
        master_resume,
        user_bio,
        reference_docs,
        qa_answers: qa_sources,
    }
    .source_text_map();

    let (mut resume_pdf_base64, mut resume_pdf_path, mut resume_page_count) = (None, None, None);
    let (mut cover_letter_pdf_base64, mut cover_letter_pdf_path) = (None, None);

    if let Some(folder) = &record.folder_path {
        let dir = Path::new(folder);
        if dir.is_dir()
            && let Ok(entries) = fs::read_dir(dir)
        {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension().and_then(|s| s.to_str()) == Some("pdf")
                    && let Some(fname) = p.file_name().and_then(|s| s.to_str())
                {
                    if fname.starts_with("Resume_") && resume_pdf_base64.is_none() {
                        if let Ok(bytes) = fs::read(&p) {
                            resume_page_count = count_pdf_pages_lopdf(&bytes).ok();
                            resume_pdf_base64 = Some(BASE64_STANDARD.encode(&bytes));
                            resume_pdf_path = Some(p.to_string_lossy().to_string());
                        }
                    } else if (fname.starts_with("CoverLetter_") || fname.starts_with("Cover_Letter_"))
                        && cover_letter_pdf_base64.is_none()
                        && let Ok(bytes) = fs::read(&p)
                    {
                        cover_letter_pdf_base64 = Some(BASE64_STANDARD.encode(&bytes));
                        cover_letter_pdf_path = Some(p.to_string_lossy().to_string());
                    }
                }
            }
        }
    }

    // Fallback: compile on demand from stored tailored_resume_json if disk PDF is absent
    if resume_pdf_base64.is_none()
        && let Some(res) = &resume
        && let Ok(rendered) = render_resume_with_options(res, &settings.pdf)
    {
        resume_page_count = Some(rendered.page_count);
        resume_pdf_base64 = Some(BASE64_STANDARD.encode(&rendered.bytes));
    }

    Ok(ApplicationDetail {
        record,
        qa_sessions,
        verification,
        bullet_diffs,
        review,
        resume,
        source_texts,
        resume_pdf_base64,
        resume_pdf_path,
        resume_page_count,
        cover_letter_pdf_base64,
        cover_letter_pdf_path,
    })
}

#[tauri::command]
pub async fn update_application_status(
    state: State<'_, AppState>,
    id: String,
    status: String,
) -> AppResult<()> {
    let parsed = ApplicationStatus::parse(&status)?;
    state.db.update_application_status(&id, parsed)?;
    Ok(())
}

#[tauri::command]
pub async fn update_application_notes(
    state: State<'_, AppState>,
    id: String,
    notes: String,
) -> AppResult<()> {
    state.db.update_application_notes(&id, &notes)?;
    Ok(())
}

#[tauri::command]
pub async fn delete_application(
    state: State<'_, AppState>,
    id: String,
    delete_files_on_disk: bool,
) -> AppResult<()> {
    let removed = state.db.delete_application(&id)?;
    if delete_files_on_disk
        && let Some(folder) = removed.folder_path
    {
        let target = PathBuf::from(&folder);
        if target.is_dir() {
            let settings = state.load_settings()?;
            let vault = state.active_vault(&settings)?;
            if let (Ok(canon_target), Ok(canon_hist)) = (
                fs::canonicalize(&target),
                fs::canonicalize(&vault.paths().history_dir),
            ) && canon_target.starts_with(&canon_hist)
                && canon_target != canon_hist
            {
                let _ = fs::remove_dir_all(canon_target);
            }
        }
    }
    Ok(())
}
