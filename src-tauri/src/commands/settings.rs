use std::time::Instant;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use forge_core::db::migrations::LATEST_VERSION;
use forge_core::llm::detect::{EnvironmentScanResult, detect_providers as core_detect_providers};
use forge_core::llm::{CompletionRequest, ModelInfo, ProviderKind};
use forge_core::render::compile_sample_resume_pdf;
use forge_core::secrets::{KEYRING_SERVICE, SecretKey};
use forge_core::settings::{AppSettings, PdfRenderOptions};
use forge_core::verify::voice::DEFAULT_CLICHE_BLOCKLIST;
use serde::Serialize;
use tauri::State;

use crate::error::{AppError, AppResult};
use crate::state::AppState;

#[derive(Debug, Serialize)]
pub struct StorageDiagnostics {
    pub app_version: String,
    pub db_path: String,
    pub schema_version: i64,
    pub vault_dir: String,
    pub history_dir: String,
    pub keyring_service: String,
}

#[derive(Debug, Serialize)]
pub struct FullSettingsState {
    pub settings: AppSettings,
    pub has_openrouter_key: bool,
    pub has_openwebui_key: bool,
    pub default_cliche_blocklist: Vec<String>,
    pub diagnostics: StorageDiagnostics,
}

#[derive(Debug, Serialize)]
pub struct LiveTestResult {
    pub ok: bool,
    pub provider: String,
    pub model: String,
    pub latency_ms: u64,
    pub message: String,
    pub output_preview: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct SamplePdfPreviewResult {
    pub pdf_base64: String,
    pub page_count: usize,
    pub exceeds_one_page: bool,
    pub compact_applied: bool,
    pub warnings: Vec<String>,
}

#[tauri::command]
pub async fn settings_get_full(state: State<'_, AppState>) -> AppResult<FullSettingsState> {
    let settings = state.load_settings()?;
    let vault = state.active_vault(&settings)?;
    let has_openrouter_key = state
        .secrets
        .get_secret(SecretKey::OpenRouterApiKey)?
        .is_some();
    let has_openwebui_key = state
        .secrets
        .get_secret(SecretKey::OpenWebUiApiKey)?
        .is_some();

    Ok(FullSettingsState {
        settings,
        has_openrouter_key,
        has_openwebui_key,
        default_cliche_blocklist: DEFAULT_CLICHE_BLOCKLIST
            .iter()
            .map(|s| (*s).to_string())
            .collect(),
        diagnostics: StorageDiagnostics {
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            db_path: state.paths.db_path.to_string_lossy().to_string(),
            schema_version: LATEST_VERSION,
            vault_dir: vault.paths().vault_dir.to_string_lossy().to_string(),
            history_dir: vault.paths().history_dir.to_string_lossy().to_string(),
            keyring_service: KEYRING_SERVICE.to_string(),
        },
    })
}

#[tauri::command]
pub async fn settings_save_full(
    state: State<'_, AppState>,
    settings: AppSettings,
) -> AppResult<FullSettingsState> {
    settings.save_to_db(&state.db)?;
    settings_get_full(state).await
}

#[tauri::command]
pub async fn settings_save_secret(
    state: State<'_, AppState>,
    provider: String,
    api_key: String,
) -> AppResult<FullSettingsState> {
    let kind = ProviderKind::parse(&provider)?;
    let trimmed = api_key.trim();
    if trimmed.is_empty() {
        return Err(AppError::Validation("API key cannot be empty".into()));
    }
    match kind {
        ProviderKind::OpenRouter => state
            .secrets
            .set_secret(SecretKey::OpenRouterApiKey, trimmed)?,
        ProviderKind::OpenWebUi => state
            .secrets
            .set_secret(SecretKey::OpenWebUiApiKey, trimmed)?,
        _ => {
            return Err(AppError::Validation(format!(
                "provider '{}' does not use an API key",
                kind.as_str()
            )));
        }
    }
    settings_get_full(state).await
}

#[tauri::command]
pub async fn settings_clear_secret(
    state: State<'_, AppState>,
    provider: String,
) -> AppResult<FullSettingsState> {
    let kind = ProviderKind::parse(&provider)?;
    match kind {
        ProviderKind::OpenRouter => state.secrets.delete_secret(SecretKey::OpenRouterApiKey)?,
        ProviderKind::OpenWebUi => state.secrets.delete_secret(SecretKey::OpenWebUiApiKey)?,
        _ => {}
    }
    settings_get_full(state).await
}

#[tauri::command]
pub async fn detect_providers(state: State<'_, AppState>) -> AppResult<EnvironmentScanResult> {
    let settings = state.load_settings()?;
    Ok(core_detect_providers(&settings, state.secrets.clone()).await)
}

#[tauri::command]
pub async fn provider_list_models(
    state: State<'_, AppState>,
    provider: String,
    override_endpoint: Option<String>,
) -> AppResult<Vec<ModelInfo>> {
    let kind = ProviderKind::parse(&provider)?;
    let adapter = state.build_provider(kind, override_endpoint.as_deref())?;
    Ok(adapter.list_models().await?)
}

#[tauri::command]
pub async fn provider_test_live(
    state: State<'_, AppState>,
    provider: String,
    model: String,
    override_endpoint: Option<String>,
) -> AppResult<LiveTestResult> {
    let kind = ProviderKind::parse(&provider)?;
    let adapter = state.build_provider(kind, override_endpoint.as_deref())?;
    let started = Instant::now();

    let resolved_model = if model.trim().is_empty() {
        match adapter.list_models().await {
            Ok(list) if !list.is_empty() => list[0].id.clone(),
            Ok(_) => {
                return Ok(LiveTestResult {
                    ok: false,
                    provider: kind.as_str().to_string(),
                    model: String::new(),
                    latency_ms: started.elapsed().as_millis() as u64,
                    message: "No model selected and no models discovered.".into(),
                    output_preview: None,
                });
            }
            Err(err) => {
                return Ok(LiveTestResult {
                    ok: false,
                    provider: kind.as_str().to_string(),
                    model: String::new(),
                    latency_ms: started.elapsed().as_millis() as u64,
                    message: err.to_string(),
                    output_preview: None,
                });
            }
        }
    } else {
        model.trim().to_string()
    };

    let ping = adapter
        .complete_text(&CompletionRequest {
            model: resolved_model.clone(),
            system_prompt: "You are a health check responder.".into(),
            user_prompt: "Reply with OK.".into(),
            temperature: Some(0.0),
            max_tokens: Some(16),
            json_schema: None,
            schema_name: None,
        })
        .await;

    let latency_ms = started.elapsed().as_millis() as u64;
    match ping {
        Ok(reply) => Ok(LiveTestResult {
            ok: true,
            provider: kind.as_str().to_string(),
            model: resolved_model.clone(),
            latency_ms,
            message: format!("Live completion succeeded on {resolved_model} in {latency_ms} ms"),
            output_preview: Some(reply.trim().chars().take(120).collect()),
        }),
        Err(err) => Ok(LiveTestResult {
            ok: false,
            provider: kind.as_str().to_string(),
            model: resolved_model,
            latency_ms,
            message: err.to_string(),
            output_preview: None,
        }),
    }
}

#[tauri::command]
pub async fn pdf_compile_sample_preview(
    state: State<'_, AppState>,
    options: PdfRenderOptions,
) -> AppResult<SamplePdfPreviewResult> {
    let settings = state.load_settings()?;
    let vault = state.active_vault(&settings)?;
    let master = vault.load_master_resume()?;
    let rendered = compile_sample_resume_pdf(&master, &options)?;
    Ok(SamplePdfPreviewResult {
        pdf_base64: BASE64_STANDARD.encode(&rendered.bytes),
        page_count: rendered.page_count,
        exceeds_one_page: rendered.exceeds_one_page,
        compact_applied: rendered.compact_applied,
        warnings: rendered.warnings,
    })
}
