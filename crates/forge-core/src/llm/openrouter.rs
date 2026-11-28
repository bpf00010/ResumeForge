use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use reqwest::Client;
use serde::Deserialize;
use serde_json::json;

use crate::error::{ForgeError, Result};
use crate::llm::{CompletionRequest, LlmProvider, ModelInfo, ProviderKind};
use crate::secrets::{SecretKey, SecretStore};

pub const DEFAULT_OPENROUTER_BASE_URL: &str = "https://openrouter.ai/api/v1";

pub struct OpenRouterProvider {
    client: Client,
    base_url: String,
    secrets: Arc<dyn SecretStore>,
    enable_response_healing: bool,
}

impl OpenRouterProvider {
    pub fn new(secrets: Arc<dyn SecretStore>) -> Self {
        Self::with_base_url(DEFAULT_OPENROUTER_BASE_URL, secrets, true)
    }

    pub fn with_base_url(
        base_url: impl Into<String>,
        secrets: Arc<dyn SecretStore>,
        enable_response_healing: bool,
    ) -> Self {
        Self::with_options(base_url, secrets, enable_response_healing, 90)
    }

    pub fn with_options(
        base_url: impl Into<String>,
        secrets: Arc<dyn SecretStore>,
        enable_response_healing: bool,
        timeout_secs: u64,
    ) -> Self {
        let client = Client::builder()
            .timeout(Duration::from_secs(timeout_secs.max(5)))
            .build()
            .unwrap_or_else(|_| Client::new());
        Self {
            client,
            base_url: base_url.into().trim_end_matches('/').to_string(),
            secrets,
            enable_response_healing,
        }
    }

    fn api_key(&self) -> Result<String> {
        self.secrets
            .get_secret(SecretKey::OpenRouterApiKey)?
            .ok_or_else(|| ForgeError::Llm {
                provider: "openrouter".into(),
                message: "OpenRouter API key not configured in Credential Manager".into(),
            })
    }
}

#[derive(Deserialize)]
struct ModelsResponse {
    data: Vec<OpenRouterModel>,
}

#[derive(Deserialize)]
struct OpenRouterModel {
    id: String,
    name: Option<String>,
    context_length: Option<u64>,
}

#[derive(Deserialize)]
struct ChatCompletionResponse {
    choices: Vec<ChatChoice>,
}

#[derive(Deserialize)]
struct ChatChoice {
    message: ChatMessage,
}

#[derive(Deserialize)]
struct ChatMessage {
    content: Option<String>,
}

#[async_trait]
impl LlmProvider for OpenRouterProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::OpenRouter
    }

    async fn list_models(&self) -> Result<Vec<ModelInfo>> {
        let key = self.api_key()?;
        let url = format!("{}/models", self.base_url);
        let resp = self
            .client
            .get(&url)
            .bearer_auth(key)
            .send()
            .await
            .map_err(|e| ForgeError::Llm {
                provider: "openrouter".into(),
                message: format!("request failed: {e}"),
            })?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(ForgeError::Llm {
                provider: "openrouter".into(),
                message: format!("HTTP {status}: {body}"),
            });
        }

        let parsed: ModelsResponse = resp.json().await.map_err(|e| ForgeError::Llm {
            provider: "openrouter".into(),
            message: format!("invalid models response: {e}"),
        })?;

        Ok(parsed
            .data
            .into_iter()
            .map(|m| ModelInfo {
                name: m.name.unwrap_or_else(|| m.id.clone()),
                id: m.id,
                context_length: m.context_length,
            })
            .collect())
    }

    async fn complete_text(&self, req: &CompletionRequest) -> Result<String> {
        let key = self.api_key()?;
        let url = format!("{}/chat/completions", self.base_url);

        let mut body = json!({
            "model": req.model,
            "messages": [
                { "role": "system", "content": req.system_prompt },
                { "role": "user", "content": req.user_prompt }
            ],
            "temperature": req.temperature.unwrap_or(0.2),
        });
        if let Some(max_tokens) = req.max_tokens {
            body["max_tokens"] = json!(max_tokens);
        }
        if let Some(schema) = &req.json_schema {
            body["response_format"] = json!({
                "type": "json_schema",
                "json_schema": {
                    "name": req.schema_name.as_deref().unwrap_or("resumeforge_output"),
                    "strict": true,
                    "schema": schema
                }
            });
            if self.enable_response_healing {
                body["plugins"] = json!([{ "id": "response-healing" }]);
            }
        }

        let resp = self
            .client
            .post(&url)
            .bearer_auth(key)
            .header("HTTP-Referer", "https://resumeforge.local")
            .header("X-Title", "ResumeForge")
            .json(&body)
            .send()
            .await
            .map_err(|e| ForgeError::Llm {
                provider: "openrouter".into(),
                message: format!("request failed: {e}"),
            })?;

        if !resp.status().is_success() {
            let status = resp.status();
            let err_body = resp.text().await.unwrap_or_default();
            return Err(ForgeError::Llm {
                provider: "openrouter".into(),
                message: format!("HTTP {status}: {err_body}"),
            });
        }

        let parsed: ChatCompletionResponse = resp.json().await.map_err(|e| ForgeError::Llm {
            provider: "openrouter".into(),
            message: format!("invalid completion JSON: {e}"),
        })?;

        parsed
            .choices
            .into_iter()
            .next()
            .and_then(|c| c.message.content)
            .ok_or_else(|| ForgeError::Llm {
                provider: "openrouter".into(),
                message: "empty choices array in completion response".into(),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::MemorySecretStore;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    async fn spawn_mock_http(expected_responses: Vec<(&'static str, String)>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            for (status_line, body) in expected_responses {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut buf = [0u8; 4096];
                let _ = socket.read(&mut buf).await;
                let resp = format!(
                    "HTTP/1.1 {status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                socket.write_all(resp.as_bytes()).await.unwrap();
            }
        });
        format!("http://{addr}")
    }

    #[tokio::test]
    async fn openrouter_list_models_and_complete_with_schema() {
        let models_json = r#"{"data":[{"id":"anthropic/claude-3.5-sonnet","name":"Claude 3.5 Sonnet","context_length":200000}]}"#.to_string();
        let comp_json = r#"{"choices":[{"message":{"content":"{\"ok\":true}"}}]}"#.to_string();
        let base_url = spawn_mock_http(vec![("200 OK", models_json), ("200 OK", comp_json)]).await;

        let secrets = Arc::new(MemorySecretStore::new());
        secrets
            .set_secret(SecretKey::OpenRouterApiKey, "sk-or-mock")
            .unwrap();
        let provider = OpenRouterProvider::with_base_url(base_url, secrets, true);

        let models = provider.list_models().await.unwrap();
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].id, "anthropic/claude-3.5-sonnet");

        let out = provider
            .complete_text(&CompletionRequest {
                model: "anthropic/claude-3.5-sonnet".into(),
                system_prompt: "sys".into(),
                user_prompt: "usr".into(),
                temperature: Some(0.1),
                max_tokens: Some(512),
                json_schema: Some(json!({"type":"object"})),
                schema_name: Some("test_schema".into()),
            })
            .await
            .unwrap();
        assert_eq!(out, r#"{"ok":true}"#);
    }
}
