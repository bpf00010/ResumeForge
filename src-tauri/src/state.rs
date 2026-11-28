use std::path::PathBuf;
use std::sync::Arc;

use forge_core::db::Database;
use forge_core::llm::{
    LlmProvider, ProviderKind,
    antigravity::AntigravityProvider,
    ollama::{DEFAULT_OLLAMA_BASE_URL, OllamaProvider},
    openrouter::{DEFAULT_OPENROUTER_BASE_URL, OpenRouterProvider},
    openwebui::{DEFAULT_OPENWEBUI_BASE_URL, OpenWebUiProvider},
};
use forge_core::secrets::{KeyringSecretStore, SecretStore};
use forge_core::settings::AppSettings;
use forge_core::vault::{AppPaths, VaultStore};

use crate::error::AppResult;

/// Managed Tauri application state wrapping `forge-core` handles.
pub struct AppState {
    pub paths: AppPaths,
    pub default_vault: VaultStore,
    pub db: Database,
    pub secrets: Arc<dyn SecretStore>,
}

impl AppState {
    pub fn initialize() -> AppResult<Self> {
        let paths = AppPaths::default_paths()?;
        paths.ensure_dirs()?;
        let default_vault = VaultStore::new(paths.clone());
        let db = Database::open(&paths.db_path)?;
        let secrets: Arc<dyn SecretStore> = Arc::new(KeyringSecretStore::new());
        Ok(Self {
            paths,
            default_vault,
            db,
            secrets,
        })
    }

    pub fn load_settings(&self) -> AppResult<AppSettings> {
        Ok(AppSettings::load_from_db(&self.db)?)
    }

    pub fn active_vault(&self, settings: &AppSettings) -> AppResult<VaultStore> {
        let vault_override = settings
            .storage
            .custom_vault_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let history_override = settings
            .storage
            .custom_history_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());

        if vault_override.is_none() && history_override.is_none() {
            return Ok(self.default_vault.clone());
        }

        let mut resolved = self.paths.clone();
        if let Some(v) = vault_override {
            let vpath = PathBuf::from(v);
            resolved.vault_dir = vpath.clone();
            resolved.refs_dir = vpath.join("refs");
        }
        if let Some(h) = history_override {
            resolved.history_dir = PathBuf::from(h);
        }
        resolved.ensure_dirs()?;
        let store = VaultStore::new(resolved);
        Ok(store)
    }

    /// Build strictly the requested `ProviderKind`. Never falls back to another provider.
    pub fn build_provider(
        &self,
        kind: ProviderKind,
        endpoint_or_bin_override: Option<&str>,
    ) -> AppResult<Box<dyn LlmProvider>> {
        let settings = self.load_settings()?;
        let prof = settings.provider_profile(kind);
        let timeout_secs = settings.guardrails.timeout_secs;
        let ovr = endpoint_or_bin_override
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);

        match kind {
            ProviderKind::OpenRouter => {
                let base_url = ovr
                    .or(prof.base_url)
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| DEFAULT_OPENROUTER_BASE_URL.to_string());
                Ok(Box::new(OpenRouterProvider::with_options(
                    base_url,
                    self.secrets.clone(),
                    true,
                    timeout_secs,
                )))
            }
            ProviderKind::OpenWebUi => {
                let base_url = ovr
                    .or(prof.base_url)
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| DEFAULT_OPENWEBUI_BASE_URL.to_string());
                Ok(Box::new(OpenWebUiProvider::with_timeout(
                    base_url,
                    prof.endpoint_mode,
                    self.secrets.clone(),
                    timeout_secs,
                )))
            }
            ProviderKind::Ollama => {
                let base_url = ovr
                    .or(prof.base_url)
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| DEFAULT_OLLAMA_BASE_URL.to_string());
                Ok(Box::new(OllamaProvider::new(base_url, timeout_secs)))
            }
            ProviderKind::Antigravity => {
                let bin = ovr.or(prof.binary_path);
                Ok(Box::new(AntigravityProvider::with_timeout(
                    bin,
                    false,
                    timeout_secs,
                )))
            }
        }
    }
}
