pub mod antigravity;
pub mod detect;
pub mod ollama;
pub mod openrouter;
pub mod openwebui;
pub mod prompts;
pub mod tolerant;

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use async_trait::async_trait;
use chrono::Utc;
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::error::{ForgeError, Result};
use crate::vault::AppPaths;
use tolerant::{parse_sanitized_json, sanitize_llm_json};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderKind {
    OpenRouter,
    OpenWebUi,
    Ollama,
    Antigravity,
}

impl ProviderKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::OpenRouter => "openrouter",
            Self::OpenWebUi => "openwebui",
            Self::Ollama => "ollama",
            Self::Antigravity => "antigravity",
        }
    }

    pub fn parse(s: &str) -> Result<Self> {
        match s.trim().to_lowercase().as_str() {
            "openrouter" => Ok(Self::OpenRouter),
            "openwebui" => Ok(Self::OpenWebUi),
            "ollama" => Ok(Self::Ollama),
            "antigravity" | "agy" => Ok(Self::Antigravity),
            other => Err(ForgeError::Validation(format!(
                "unknown LLM provider: {other}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpenWebUiEndpointMode {
    ApiChatCompletions,
    OpenAiChatCompletions,
}

impl Default for OpenWebUiEndpointMode {
    fn default() -> Self {
        Self::ApiChatCompletions
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub context_length: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompletionRequest {
    pub model: String,
    pub system_prompt: String,
    pub user_prompt: String,
    pub temperature: Option<f32>,
    pub max_tokens: Option<u32>,
    /// Optional JSON schema object used by providers supporting structured output.
    pub json_schema: Option<serde_json::Value>,
    pub schema_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelSplit {
    pub primary_model: String,
    pub fast_model: Option<String>,
}

impl ModelSplit {
    pub fn fast_or_primary(&self) -> &str {
        self.fast_model
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&self.primary_model)
    }
}

#[async_trait]
pub trait LlmProvider: Send + Sync {
    fn kind(&self) -> ProviderKind;
    async fn list_models(&self) -> Result<Vec<ModelInfo>>;
    async fn complete_text(&self, req: &CompletionRequest) -> Result<String>;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmAttemptDiagnostic {
    pub attempt: usize,
    pub raw_output: String,
    pub sanitized_json: String,
    pub parse_error: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmErrorDiagnostic {
    pub timestamp: String,
    pub provider: String,
    pub model: String,
    pub operation: String,
    pub expected_schema: String,
    pub attempts: Vec<LlmAttemptDiagnostic>,
    pub final_error: String,
}

pub fn write_llm_error_log(path: &Path, diagnostic: &LlmErrorDiagnostic) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let body = serde_json::to_string_pretty(diagnostic)?;
    std::fs::write(path, body)?;
    Ok(())
}

fn resolve_log_path(explicit: Option<&Path>) -> Option<PathBuf> {
    explicit
        .map(Path::to_path_buf)
        .or_else(|| AppPaths::default_paths().ok().map(|p| p.last_llm_error_log_path()))
}

/// Complete a prompt and parse sanitized JSON into `T`, performing 1 automatic JSON repair retry
/// on malformed or schema-mismatched output and persisting full diagnostics on failure.
pub async fn complete_json<T: DeserializeOwned>(
    provider: &dyn LlmProvider,
    req: &CompletionRequest,
) -> Result<T> {
    let op = req.schema_name.as_deref().unwrap_or("llm_json");
    complete_json_with_diagnostics(provider, req, op, op, None).await
}

pub async fn complete_json_with_diagnostics<T: DeserializeOwned>(
    provider: &dyn LlmProvider,
    req: &CompletionRequest,
    operation: &str,
    expected_schema: &str,
    error_log_path: Option<&Path>,
) -> Result<T> {
    let provider_name = provider.kind().as_str().to_string();
    let mut attempts = Vec::new();

    let raw1 = provider.complete_text(req).await?;
    let clean1 = sanitize_llm_json(&raw1);
    match serde_json::from_str::<T>(&clean1) {
        Ok(val) => return Ok(val),
        Err(err1) => {
            attempts.push(LlmAttemptDiagnostic {
                attempt: 1,
                raw_output: raw1.clone(),
                sanitized_json: clean1,
                parse_error: err1.to_string(),
            });

            // 1 targeted JSON format/schema repair retry if another response is available
            let repair_prompt = format!(
                "Your previous JSON output for `{operation}` failed schema parsing:\n\
                 Error: {err1}\n\
                 Expected schema: {expected_schema}\n\n\
                 Previous raw response:\n{raw1}\n\n\
                 Return ONLY valid raw JSON matching `{operation}` without markdown fences or commentary."
            );
            let repair_req = CompletionRequest {
                model: req.model.clone(),
                system_prompt: req.system_prompt.clone(),
                user_prompt: repair_prompt,
                temperature: Some(0.0),
                max_tokens: req.max_tokens,
                json_schema: req.json_schema.clone(),
                schema_name: req.schema_name.clone(),
            };

            if let Ok(raw2) = provider.complete_text(&repair_req).await {
                let clean2 = sanitize_llm_json(&raw2);
                match serde_json::from_str::<T>(&clean2) {
                    Ok(val2) => return Ok(val2),
                    Err(err2) => {
                        attempts.push(LlmAttemptDiagnostic {
                            attempt: 2,
                            raw_output: raw2,
                            sanitized_json: clean2,
                            parse_error: err2.to_string(),
                        });
                    }
                }
            }
        }
    }

    let last_err = attempts
        .last()
        .map(|a| a.parse_error.clone())
        .unwrap_or_else(|| "unknown JSON parse failure".to_string());

    let log_target = resolve_log_path(error_log_path);
    let diagnostic = LlmErrorDiagnostic {
        timestamp: Utc::now().to_rfc3339(),
        provider: provider_name.clone(),
        model: req.model.clone(),
        operation: operation.to_string(),
        expected_schema: expected_schema.to_string(),
        attempts,
        final_error: last_err.clone(),
    };

    let saved_path = if let Some(ref p) = log_target {
        if write_llm_error_log(p, &diagnostic).is_ok() {
            Some(p.to_string_lossy().to_string())
        } else {
            None
        }
    } else {
        None
    };

    let suffix = saved_path
        .map(|p| format!(" (full raw response saved to {p})"))
        .unwrap_or_default();

    Err(ForgeError::Llm {
        provider: provider_name,
        message: format!("failed to parse JSON response for '{operation}': {last_err}{suffix}"),
    })
}

pub fn parse_json_payload<T: DeserializeOwned>(raw: &str, provider_name: &str) -> Result<T> {
    let cleaned = sanitize_llm_json(raw);
    parse_sanitized_json::<T>(raw).map_err(|e| ForgeError::Llm {
        provider: provider_name.to_string(),
        message: format!(
            "failed to parse JSON response: {e}; sanitized snippet: {}",
            truncate(&cleaned, 400)
        ),
    })
}

fn truncate(s: &str, max: usize) -> &str {
    if s.len() <= max {
        s
    } else {
        &s[..s.floor_char_boundary(max)]
    }
}

/// Deterministic scripted mock LLM provider for pipeline and auto-repair tests.
pub struct MockLlmProvider {
    pub models: Vec<ModelInfo>,
    responses: Mutex<VecDeque<String>>,
    pub captured_requests: Mutex<Vec<CompletionRequest>>,
}

impl MockLlmProvider {
    pub fn with_responses(responses: Vec<String>) -> Self {
        Self {
            models: vec![ModelInfo {
                id: "mock-model".into(),
                name: "Mock Model".into(),
                context_length: Some(128_000),
            }],
            responses: Mutex::new(VecDeque::from(responses)),
            captured_requests: Mutex::new(Vec::new()),
        }
    }
}

#[async_trait]
impl LlmProvider for MockLlmProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::OpenRouter
    }

    async fn list_models(&self) -> Result<Vec<ModelInfo>> {
        Ok(self.models.clone())
    }

    async fn complete_text(&self, req: &CompletionRequest) -> Result<String> {
        self.captured_requests.lock().unwrap().push(req.clone());
        self.responses
            .lock()
            .unwrap()
            .pop_front()
            .ok_or_else(|| ForgeError::Llm {
                provider: "mock".into(),
                message: "no more scripted mock responses".into(),
            })
    }
}
