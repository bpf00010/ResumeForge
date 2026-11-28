use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use reqwest::Client;
use serde::Deserialize;
use serde_json::json;

use crate::error::{ForgeError, Result};
use crate::llm::{CompletionRequest, LlmProvider, ModelInfo, OpenWebUiEndpointMode, ProviderKind};
use crate::secrets::{SecretKey, SecretStore};

pub const DEFAULT_OPENWEBUI_BASE_URL: &str = "http://127.0.0.1:12000";

pub struct OpenWebUiProvider {
    client: Client,
    base_url: String,
    endpoint_mode: OpenWebUiEndpointMode,
    secrets: Arc<dyn SecretStore>,
}

impl OpenWebUiProvider {
    pub fn new(
        base_url: impl Into<String>,
        endpoint_mode: OpenWebUiEndpointMode,
        secrets: Arc<dyn SecretStore>,
    ) -> Self {
        Self::with_timeout(base_url, endpoint_mode, secrets, 90)
    }

    pub fn with_timeout(
        base_url: impl Into<String>,
        endpoint_mode: OpenWebUiEndpointMode,
        secrets: Arc<dyn SecretStore>,
        timeout_secs: u64,
    ) -> Self {
        let client = Client::builder()
            .timeout(Duration::from_secs(timeout_secs.max(5)))
            .build()
            .unwrap_or_else(|_| Client::new());
        Self {
            client,
            base_url: base_url.into().trim_end_matches('/').to_string(),
            endpoint_mode,
            secrets,
        }
    }

    pub fn completion_url(&self) -> String {
        match self.endpoint_mode {
            OpenWebUiEndpointMode::ApiChatCompletions => {
                format!("{}/api/chat/completions", self.base_url)
            }
            OpenWebUiEndpointMode::OpenAiChatCompletions => {
                format!("{}/openai/chat/completions", self.base_url)
            }
        }
    }

    fn optional_token(&self) -> Result<Option<String>> {
        self.secrets.get_secret(SecretKey::OpenWebUiApiKey)
    }
}

#[derive(Deserialize)]
struct OpenWebUiModelsResponse {
    data: Vec<OpenWebUiModel>,
}

#[derive(Deserialize)]
struct OpenWebUiModel {
    id: String,
    name: Option<String>,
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
impl LlmProvider for OpenWebUiProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::OpenWebUi
    }

    async fn list_models(&self) -> Result<Vec<ModelInfo>> {
        let url = format!("{}/api/models", self.base_url);
        let mut req = self.client.get(&url);
        if let Some(token) = self.optional_token()? {
            req = req.bearer_auth(token);
        }
        let resp = req.send().await.map_err(|e| ForgeError::Llm {
            provider: "openwebui".into(),
            message: format!("request failed: {e}"),
        })?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(ForgeError::Llm {
                provider: "openwebui".into(),
                message: format!("HTTP {status}: {body}"),
            });
        }

        let parsed: OpenWebUiModelsResponse = resp.json().await.map_err(|e| ForgeError::Llm {
            provider: "openwebui".into(),
            message: format!("invalid /api/models JSON: {e}"),
        })?;

        Ok(parsed
            .data
            .into_iter()
            .map(|m| ModelInfo {
                name: m.name.unwrap_or_else(|| m.id.clone()),
                id: m.id,
                context_length: None,
            })
            .collect())
    }

    async fn complete_text(&self, req: &CompletionRequest) -> Result<String> {
        let url = self.completion_url();
        let mut body = json!({
            "model": req.model,
            "messages": [
                { "role": "system", "content": req.system_prompt },
                { "role": "user", "content": req.user_prompt }
            ],
            "temperature": req.temperature.unwrap_or(0.2),
            "stream": false
        });
        if let Some(max_tokens) = req.max_tokens {
            body["max_tokens"] = json!(max_tokens);
        }

        let mut http_req = self.client.post(&url).json(&body);
        if let Some(token) = self.optional_token()? {
            http_req = http_req.bearer_auth(token);
        }
        let resp = http_req.send().await.map_err(|e| ForgeError::Llm {
            provider: "openwebui".into(),
            message: format!("request failed: {e}"),
        })?;

        if !resp.status().is_success() {
            let status = resp.status();
            let err_body = resp.text().await.unwrap_or_default();
            return Err(ForgeError::Llm {
                provider: "openwebui".into(),
                message: format!("HTTP {status}: {err_body}"),
            });
        }

        let parsed: ChatCompletionResponse = resp.json().await.map_err(|e| ForgeError::Llm {
            provider: "openwebui".into(),
            message: format!("invalid completion JSON: {e}"),
        })?;

        parsed
            .choices
            .into_iter()
            .next()
            .and_then(|c| c.message.content)
            .ok_or_else(|| ForgeError::Llm {
                provider: "openwebui".into(),
                message: "empty choices in completion response".into(),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::MemorySecretStore;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn openwebui_supports_both_endpoint_modes_and_models() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let base = format!("http://{addr}");

        tokio::spawn(async move {
            let responses = [
                r#"{"data":[{"id":"qwen2.5:14b","name":"Qwen 2.5 14B"}]}"#,
                r#"{"choices":[{"message":{"content":"hello from api"}}]}"#,
                r#"{"choices":[{"message":{"content":"hello from openai"}}]}"#,
            ];
            for body in responses {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut buf = [0u8; 4096];
                let _ = sock.read(&mut buf).await;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                sock.write_all(resp.as_bytes()).await.unwrap();
            }
        });

        let secrets = Arc::new(MemorySecretStore::new());
        secrets
            .set_secret(SecretKey::OpenWebUiApiKey, "owui-token")
            .unwrap();

        let p1 = OpenWebUiProvider::new(&base, OpenWebUiEndpointMode::ApiChatCompletions, secrets.clone());
        assert!(p1.completion_url().ends_with("/api/chat/completions"));
        let models = p1.list_models().await.unwrap();
        assert_eq!(models[0].id, "qwen2.5:14b");

        let req = CompletionRequest {
            model: "qwen2.5:14b".into(),
            system_prompt: "sys".into(),
            user_prompt: "hi".into(),
            temperature: None,
            max_tokens: None,
            json_schema: None,
            schema_name: None,
        };
        assert_eq!(p1.complete_text(&req).await.unwrap(), "hello from api");

        let p2 = OpenWebUiProvider::new(&base, OpenWebUiEndpointMode::OpenAiChatCompletions, secrets);
        assert!(p2.completion_url().ends_with("/openai/chat/completions"));
        assert_eq!(p2.complete_text(&req).await.unwrap(), "hello from openai");
    }
}
