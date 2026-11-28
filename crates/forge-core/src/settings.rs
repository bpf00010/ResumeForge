use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::db::Database;
use crate::error::Result;
use crate::llm::{OpenWebUiEndpointMode, ProviderKind};
use crate::verify::voice::{DEFAULT_CLICHE_BLOCKLIST, DEFAULT_REWRITE_RATIO_WARNING_THRESHOLD, VoiceConfig};

pub const SETTINGS_JSON_KEY: &str = "app.settings.v1";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderProfile {
    pub primary_model: String,
    pub fast_model: String,
    pub base_url: Option<String>,
    pub endpoint_mode: OpenWebUiEndpointMode,
    pub binary_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GuardrailSettings {
    pub default_mode: String, // "auto" | "qa" | "review"
    pub timeout_secs: u64,
    pub temperature_scoring: f32,
    pub temperature_writing: f32,
    pub max_repair_retries: usize,
    pub strict_enforcement: bool,
    pub rewrite_ratio_warning_threshold: f64,
    pub cliche_blocklist: Vec<String>,
}

impl Default for GuardrailSettings {
    fn default() -> Self {
        Self {
            default_mode: "auto".to_string(),
            timeout_secs: 90,
            temperature_scoring: 0.1,
            temperature_writing: 0.2,
            max_repair_retries: 1,
            strict_enforcement: true,
            rewrite_ratio_warning_threshold: DEFAULT_REWRITE_RATIO_WARNING_THRESHOLD,
            cliche_blocklist: DEFAULT_CLICHE_BLOCKLIST
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
        }
    }
}

impl GuardrailSettings {
    pub fn to_voice_config(&self) -> VoiceConfig {
        VoiceConfig {
            blocklist: self.cliche_blocklist.clone(),
            max_cover_letter_paragraphs: 3,
            max_em_dashes_cover_letter: 2,
            rewrite_ratio_warning_threshold: self.rewrite_ratio_warning_threshold,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OnePagePolicy {
    Warn,
    AutoTrim,
}

impl Default for OnePagePolicy {
    fn default() -> Self {
        Self::AutoTrim
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfRenderOptions {
    pub margin_x_in: f32,
    pub margin_y_in: f32,
    pub font_size_pt: f32,
    pub section_spacing_pt: f32,
    pub one_page_policy: OnePagePolicy,
    pub folder_template: String,
}

impl Default for PdfRenderOptions {
    fn default() -> Self {
        Self {
            margin_x_in: 0.65,
            margin_y_in: 0.55,
            font_size_pt: 10.0,
            section_spacing_pt: 11.0,
            one_page_policy: OnePagePolicy::AutoTrim,
            folder_template: "YYYY-MM-DD_{company}_{role}".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageSettings {
    pub theme: String, // "dark" | "light"
    pub custom_vault_dir: Option<String>,
    pub custom_history_dir: Option<String>,
}

impl Default for StorageSettings {
    fn default() -> Self {
        Self {
            theme: "dark".to_string(),
            custom_vault_dir: None,
            custom_history_dir: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub active_provider: ProviderKind,
    pub providers: HashMap<String, ProviderProfile>,
    pub guardrails: GuardrailSettings,
    pub pdf: PdfRenderOptions,
    pub storage: StorageSettings,
}

impl Default for AppSettings {
    fn default() -> Self {
        let mut providers = HashMap::new();
        providers.insert(
            "openwebui".to_string(),
            ProviderProfile {
                primary_model: String::new(),
                fast_model: String::new(),
                base_url: Some("http://127.0.0.1:12000".to_string()),
                endpoint_mode: OpenWebUiEndpointMode::ApiChatCompletions,
                binary_path: None,
            },
        );
        providers.insert(
            "ollama".to_string(),
            ProviderProfile {
                primary_model: String::new(),
                fast_model: String::new(),
                base_url: Some("http://127.0.0.1:11434".to_string()),
                endpoint_mode: OpenWebUiEndpointMode::OpenAiChatCompletions,
                binary_path: None,
            },
        );
        providers.insert(
            "antigravity".to_string(),
            ProviderProfile {
                primary_model: "gemini-2.5-pro".to_string(),
                fast_model: "gemini-2.5-flash".to_string(),
                base_url: None,
                endpoint_mode: OpenWebUiEndpointMode::ApiChatCompletions,
                binary_path: None,
            },
        );
        providers.insert(
            "openrouter".to_string(),
            ProviderProfile {
                primary_model: String::new(),
                fast_model: String::new(),
                base_url: Some("https://openrouter.ai/api/v1".to_string()),
                endpoint_mode: OpenWebUiEndpointMode::OpenAiChatCompletions,
                binary_path: None,
            },
        );

        Self {
            active_provider: ProviderKind::OpenWebUi,
            providers,
            guardrails: GuardrailSettings::default(),
            pdf: PdfRenderOptions::default(),
            storage: StorageSettings::default(),
        }
    }
}

impl AppSettings {
    pub fn provider_profile(&self, kind: ProviderKind) -> ProviderProfile {
        let key = kind.as_str();
        self.providers.get(key).cloned().unwrap_or_else(|| {
            AppSettings::default()
                .providers
                .remove(key)
                .expect("default provider profile exists")
        })
    }

    pub fn load_from_db(db: &Database) -> Result<Self> {
        if let Some(raw) = db.get_setting(SETTINGS_JSON_KEY)?
            && let Ok(mut parsed) = serde_json::from_str::<AppSettings>(&raw)
        {
            // Ensure all 4 providers exist even if upgrading from older settings
            let defaults = AppSettings::default();
            for (k, v) in defaults.providers {
                parsed.providers.entry(k).or_insert(v);
            }
            return Ok(parsed);
        }

        // Migrate legacy v0 flat keys if present
        let mut settings = AppSettings::default();
        if let Some(p) = db.get_setting("llm.active_provider")?
            && let Ok(kind) = ProviderKind::parse(&p)
        {
            settings.active_provider = kind;
        }
        let legacy_primary = db.get_setting("llm.primary_model")?.unwrap_or_default();
        let legacy_fast = db.get_setting("llm.fast_model")?.unwrap_or_default();
        if !legacy_primary.is_empty() || !legacy_fast.is_empty() {
            if let Some(prof) = settings.providers.get_mut(settings.active_provider.as_str()) {
                if !legacy_primary.is_empty() {
                    prof.primary_model = legacy_primary;
                }
                if !legacy_fast.is_empty() {
                    prof.fast_model = legacy_fast;
                }
            }
        }
        if let Some(url) = db.get_setting("llm.openwebui_url")?
            && !url.trim().is_empty()
            && let Some(prof) = settings.providers.get_mut("openwebui")
        {
            prof.base_url = Some(url);
        }
        if let Some(mode) = db.get_setting("llm.openwebui_endpoint_mode")?
            && let Some(prof) = settings.providers.get_mut("openwebui")
        {
            prof.endpoint_mode = if mode == "openai_chat_completions" {
                OpenWebUiEndpointMode::OpenAiChatCompletions
            } else {
                OpenWebUiEndpointMode::ApiChatCompletions
            };
        }
        if let Some(bin) = db.get_setting("llm.agy_binary_path")?
            && !bin.trim().is_empty()
            && let Some(prof) = settings.providers.get_mut("antigravity")
        {
            prof.binary_path = Some(bin);
        }
        if let Some(theme) = db.get_setting("ui.theme")?
            && (theme == "dark" || theme == "light")
        {
            settings.storage.theme = theme;
        }
        Ok(settings)
    }

    pub fn save_to_db(&self, db: &Database) -> Result<()> {
        let json = serde_json::to_string(self)?;
        db.set_setting(SETTINGS_JSON_KEY, &json)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_roundtrip_sqlite() {
        let db = Database::open_in_memory().unwrap();
        let mut s = AppSettings::default();
        s.active_provider = ProviderKind::Ollama;
        s.guardrails.timeout_secs = 45;
        s.pdf.margin_x_in = 0.5;
        s.save_to_db(&db).unwrap();

        let loaded = AppSettings::load_from_db(&db).unwrap();
        assert_eq!(loaded.active_provider, ProviderKind::Ollama);
        assert_eq!(loaded.guardrails.timeout_secs, 45);
        assert!((loaded.pdf.margin_x_in - 0.5).abs() < 0.001);
        assert!(loaded.providers.contains_key("openwebui"));
        assert!(loaded.providers.contains_key("ollama"));
        assert!(loaded.providers.contains_key("antigravity"));
        assert!(loaded.providers.contains_key("openrouter"));
    }
}
