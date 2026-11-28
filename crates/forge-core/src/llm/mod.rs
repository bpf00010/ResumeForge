pub mod antigravity;
pub mod detect;
pub mod ollama;
pub mod openrouter;
pub mod openwebui;
pub mod prompts;

use std::collections::VecDeque;
use std::sync::Mutex;

use async_trait::async_trait;
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::error::{ForgeError, Result};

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

/// Complete a prompt and parse strict JSON into `T`, stripping markdown code fences if present.
pub async fn complete_json<T: DeserializeOwned>(
    provider: &dyn LlmProvider,
    req: &CompletionRequest,
) -> Result<T> {
    let raw = provider.complete_text(req).await?;
    parse_json_payload::<T>(&raw, provider.kind().as_str())
}

pub fn parse_json_payload<T: DeserializeOwned>(raw: &str, provider_name: &str) -> Result<T> {
    let stripped = strip_markdown_fences(raw);
    if let Ok(val) = serde_json::from_str::<T>(stripped) {
        return Ok(val);
    }
    // Fallback: locate outermost `{ ... }` or `[ ... ]` block
    if let Some(sliced) = extract_json_block(stripped)
        && let Ok(val) = serde_json::from_str::<T>(sliced)
    {
        return Ok(val);
    }
    serde_json::from_str::<T>(stripped).map_err(|e| ForgeError::Llm {
        provider: provider_name.to_string(),
        message: format!(
            "failed to parse JSON response: {e}; raw snippet: {}",
            truncate(stripped, 300)
        ),
    })
}

fn strip_markdown_fences(s: &str) -> &str {
    let trimmed = s.trim();
    if let Some(rest) = trimmed.strip_prefix("```json") {
        return rest.trim().strip_suffix("```").unwrap_or(rest).trim();
    }
    if let Some(rest) = trimmed.strip_prefix("```") {
        return rest.trim().strip_suffix("```").unwrap_or(rest).trim();
    }
    trimmed
}

fn extract_json_block(s: &str) -> Option<&str> {
    let obj_start = s.find('{');
    let arr_start = s.find('[');
    let (start, open, close) = match (obj_start, arr_start) {
        (Some(o), Some(a)) if a < o => (a, '[', ']'),
        (Some(o), _) => (o, '{', '}'),
        (None, Some(a)) => (a, '[', ']'),
        (None, None) => return None,
    };
    let mut depth = 0usize;
    let mut in_str = false;
    let mut escaped = false;
    for (rel_idx, ch) in s[start..].char_indices() {
        if in_str {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        if ch == '"' {
            in_str = true;
        } else if ch == open {
            depth += 1;
        } else if ch == close {
            depth -= 1;
            if depth == 0 {
                return Some(&s[start..=start + rel_idx]);
            }
        }
    }
    None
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
