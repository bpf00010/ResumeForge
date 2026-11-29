use std::path::PathBuf;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use chrono::Utc;
use forge_core::llm::ProviderKind;
use forge_core::render::compile_sample_resume_pdf;
use forge_core::vault::ai_import::{
    VaultClarificationAnswer, VaultExtractionDraft, extract_vault_with_llm_and_log,
    finalize_vault_with_llm_and_log,
};
use forge_core::vault::backup::{BackupSummary, export_vault_backup, import_vault_backup};
use forge_core::vault::import::{extract_text_from_file, parse_draft_master_resume};
use forge_core::vault::{
    MasterResume, ReferenceDoc, UserBio, assign_canonical_ids, detect_placeholders,
    sanitize_filename,
};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::commands::settings::SamplePdfPreviewResult;

use crate::error::{AppError, AppResult};
use crate::state::AppState;

#[derive(Debug, Serialize)]
pub struct VaultSnapshot {
    pub is_empty: bool,
    pub master_resume: MasterResume,
    pub master_resume_yaml: String,
    pub placeholder_warnings: Vec<String>,
    pub user_bio: UserBio,
    pub reference_docs: Vec<ReferenceDoc>,
    pub vault_dir: String,
    pub history_dir: String,
}

#[derive(Debug, Serialize)]
pub struct DraftImportResult {
    pub draft: MasterResume,
    pub yaml: String,
}

#[derive(Debug, Deserialize)]
pub struct SaveRefDocInput {
    pub id: Option<String>,
    pub title: String,
    pub filename: Option<String>,
    pub source_type: Option<String>,
    pub content: String,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[tauri::command]
pub async fn vault_get_state(state: State<'_, AppState>) -> AppResult<VaultSnapshot> {
    let settings = state.load_settings()?;
    let vault = state.active_vault(&settings)?;
    let is_empty = vault.is_vault_empty();
    let (master_resume, master_resume_yaml, placeholder_warnings) = if is_empty {
        (MasterResume::default(), String::new(), Vec::new())
    } else {
        let mr = vault.load_master_resume()?;
        let yaml = mr.to_yaml_string()?;
        let warnings = detect_placeholders(&mr);
        (mr, yaml, warnings)
    };
    let user_bio = vault.load_user_bio()?;
    let reference_docs = state.db.list_reference_docs()?;
    Ok(VaultSnapshot {
        is_empty,
        master_resume,
        master_resume_yaml,
        placeholder_warnings,
        user_bio,
        reference_docs,
        vault_dir: vault.paths().vault_dir.to_string_lossy().to_string(),
        history_dir: vault.paths().history_dir.to_string_lossy().to_string(),
    })
}

#[tauri::command]
pub async fn vault_load_sample_engineering_vault(
    state: State<'_, AppState>,
) -> AppResult<VaultSnapshot> {
    let settings = state.load_settings()?;
    let vault = state.active_vault(&settings)?;
    vault.load_sample_engineering_vault(&state.db)?;
    vault_get_state(state).await
}

#[tauri::command]
pub async fn vault_save_master_resume(
    state: State<'_, AppState>,
    mut resume: MasterResume,
) -> AppResult<VaultSnapshot> {
    let settings = state.load_settings()?;
    let vault = state.active_vault(&settings)?;
    assign_canonical_ids(&mut resume);
    vault.save_master_resume(&resume)?;
    vault_get_state(state).await
}

#[derive(Debug, Deserialize)]
pub struct VaultAiExtractInput {
    pub provider: String,
    pub model: String,
    pub text_or_path: String,
    pub is_file_path: bool,
    pub extra_notes: Option<String>,
    #[serde(default)]
    pub merge_with_existing: bool,
}

#[derive(Debug, Deserialize)]
pub struct VaultAiFinalizeInput {
    pub provider: String,
    pub model: String,
    pub draft_resume: MasterResume,
    pub draft_bio_markdown: String,
    #[serde(default)]
    pub answers: Vec<VaultClarificationAnswer>,
}

#[tauri::command]
pub async fn vault_ai_extract(
    state: State<'_, AppState>,
    input: VaultAiExtractInput,
) -> AppResult<VaultExtractionDraft> {
    if input.model.trim().is_empty() {
        return Err(AppError::Validation("Model is required for AI extraction".into()));
    }
    let raw = if input.is_file_path {
        let path = PathBuf::from(&input.text_or_path);
        if !path.is_file() {
            return Err(AppError::Validation(format!(
                "import file does not exist: {}",
                input.text_or_path
            )));
        }
        extract_text_from_file(&path)?
    } else {
        input.text_or_path
    };
    if raw.trim().is_empty() {
        return Err(AppError::Validation("resume content is empty".into()));
    }

    let settings = state.load_settings()?;
    let vault = state.active_vault(&settings)?;
    let existing = if input.merge_with_existing && !vault.is_vault_empty() {
        vault.load_master_resume().ok()
    } else {
        None
    };

    let kind = ProviderKind::parse(&input.provider)?;
    let provider = state.build_provider(kind, None)?;
    let log_path = state.paths.last_llm_error_log_path();
    Ok(extract_vault_with_llm_and_log(
        provider.as_ref(),
        input.model.trim(),
        &raw,
        input.extra_notes.as_deref(),
        existing.as_ref(),
        Some(&log_path),
    )
    .await?)
}

#[tauri::command]
pub async fn vault_ai_finalize(
    state: State<'_, AppState>,
    input: VaultAiFinalizeInput,
) -> AppResult<VaultSnapshot> {
    let settings = state.load_settings()?;
    let vault = state.active_vault(&settings)?;
    let kind = ProviderKind::parse(&input.provider)?;
    let provider = state.build_provider(kind, None)?;
    let log_path = state.paths.last_llm_error_log_path();

    let (final_resume, final_bio) = finalize_vault_with_llm_and_log(
        provider.as_ref(),
        input.model.trim(),
        input.draft_resume,
        input.draft_bio_markdown,
        &input.answers,
        Some(&log_path),
    )
    .await?;

    vault.save_master_resume(&final_resume)?;
    vault.save_user_bio(&final_bio.raw_markdown)?;
    vault_get_state(state).await
}

#[tauri::command]
pub async fn vault_preview_master_pdf(
    state: State<'_, AppState>,
    resume: Option<MasterResume>,
) -> AppResult<SamplePdfPreviewResult> {
    let settings = state.load_settings()?;
    let vault = state.active_vault(&settings)?;
    let mut mr = match resume {
        Some(r) => r,
        None => vault.load_master_resume()?,
    };
    assign_canonical_ids(&mut mr);
    let rendered = compile_sample_resume_pdf(&mr, &settings.pdf)?;
    Ok(SamplePdfPreviewResult {
        pdf_base64: BASE64_STANDARD.encode(&rendered.bytes),
        page_count: rendered.page_count,
        exceeds_one_page: rendered.exceeds_one_page,
        compact_applied: rendered.compact_applied,
        warnings: rendered.warnings,
    })
}

#[tauri::command]
pub async fn vault_save_master_resume_yaml(
    state: State<'_, AppState>,
    yaml: String,
) -> AppResult<VaultSnapshot> {
    let settings = state.load_settings()?;
    let vault = state.active_vault(&settings)?;
    let parsed = MasterResume::from_yaml_str(&yaml)?;
    vault.save_master_resume(&parsed)?;
    vault_get_state(state).await
}

#[tauri::command]
pub async fn vault_save_user_bio(
    state: State<'_, AppState>,
    markdown: String,
) -> AppResult<UserBio> {
    let settings = state.load_settings()?;
    let vault = state.active_vault(&settings)?;
    Ok(vault.save_user_bio(&markdown)?)
}

#[tauri::command]
pub async fn vault_upsert_reference_doc(
    state: State<'_, AppState>,
    input: SaveRefDocInput,
) -> AppResult<ReferenceDoc> {
    let settings = state.load_settings()?;
    let vault = state.active_vault(&settings)?;
    let now = Utc::now().to_rfc3339();
    let existing = match &input.id {
        Some(id) => state
            .db
            .list_reference_docs()?
            .into_iter()
            .find(|d| &d.id == id),
        None => None,
    };

    let id = match input.id {
        Some(id) if !id.trim().is_empty() => id,
        _ => state.db.next_reference_doc_id()?,
    };
    let filename = input
        .filename
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("{}.md", sanitize_filename(&input.title)));
    let doc = ReferenceDoc {
        id,
        title: input.title.trim().to_string(),
        filename,
        source_type: input
            .source_type
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "markdown".to_string()),
        word_count: input.content.split_whitespace().count(),
        content: input.content,
        tags: input.tags,
        created_at: existing.map(|d| d.created_at).unwrap_or_else(|| now.clone()),
        updated_at: now,
    };

    state.db.upsert_reference_doc(&doc)?;
    vault.mirror_reference_doc(&doc)?;
    Ok(doc)
}

#[tauri::command]
pub async fn vault_delete_reference_doc(
    state: State<'_, AppState>,
    id: String,
) -> AppResult<()> {
    let settings = state.load_settings()?;
    let vault = state.active_vault(&settings)?;
    if let Some(removed) = state.db.delete_reference_doc(&id)? {
        vault.delete_mirrored_reference_doc(&removed)?;
    }
    Ok(())
}

#[tauri::command]
pub async fn vault_import_reference_file(
    state: State<'_, AppState>,
    file_path: String,
    title: Option<String>,
) -> AppResult<ReferenceDoc> {
    let path = PathBuf::from(&file_path);
    let content = extract_text_from_file(&path)?;
    let fname = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("reference.txt")
        .to_string();
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("txt")
        .to_lowercase();
    let resolved_title = title
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            path.file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Reference")
                .to_string()
        });

    vault_upsert_reference_doc(
        state,
        SaveRefDocInput {
            id: None,
            title: resolved_title,
            filename: Some(fname),
            source_type: Some(ext),
            content,
            tags: vec!["imported".to_string()],
        },
    )
    .await
}

#[tauri::command]
pub async fn vault_import_master_resume_draft(
    text_or_path: String,
    is_file_path: bool,
) -> AppResult<DraftImportResult> {
    let raw = if is_file_path {
        let path = PathBuf::from(&text_or_path);
        if !path.exists() {
            return Err(AppError::Validation(format!(
                "import file does not exist: {text_or_path}"
            )));
        }
        extract_text_from_file(&path)?
    } else {
        text_or_path
    };

    if raw.trim().is_empty() {
        return Err(AppError::Validation(
            "imported resume content is empty".into(),
        ));
    }

    let draft = parse_draft_master_resume(&raw);
    let yaml = draft.to_yaml_string()?;
    Ok(DraftImportResult { draft, yaml })
}

#[tauri::command]
pub async fn export_vault_backup_cmd(
    state: State<'_, AppState>,
    dest_zip_path: String,
) -> AppResult<BackupSummary> {
    let settings = state.load_settings()?;
    let vault = state.active_vault(&settings)?;
    Ok(export_vault_backup(
        &state.db,
        &vault,
        &PathBuf::from(dest_zip_path),
    )?)
}

#[tauri::command]
pub async fn import_vault_backup_cmd(
    state: State<'_, AppState>,
    src_zip_path: String,
) -> AppResult<BackupSummary> {
    let settings = state.load_settings()?;
    let vault = state.active_vault(&settings)?;
    Ok(import_vault_backup(
        &state.db,
        &vault,
        &PathBuf::from(src_zip_path),
    )?)
}
