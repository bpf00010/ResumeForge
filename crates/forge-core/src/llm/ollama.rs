use std::time::Duration;

use async_trait::async_trait;
use reqwest::Client;
use serde::Deserialize;
use serde_json::json;

use crate::error::{ForgeError, Result};
use crate::llm::{CompletionRequest, LlmProvider, ModelInfo, ProviderKind};

pub const DEFAULT_OLLAMA_BASE_URL: &str = "http://127.0.0.1:11434";

pub struct OllamaProvider {
    client: Client,
    base_url: String,
}

impl OllamaProvider {
    pub fn new(base_url: impl Into<String>, timeout_secs: u64) -> Self {
        let client = Client::builder()
            .timeout(Duration::from_secs(timeout_secs.max(5)))
            .build()
            .unwrap_or_else(|_| Client::new());
        Self {
            client,
            base_url: base_url.into().trim_end_matches('/').to_string(),
        }
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }
}

#[derive(Deserialize)]
struct OpenAiModelsResponse {
    data: Vec<OpenAiModel>,
}

#[derive(Deserialize)]
struct OpenAiModel {
    id: String,
}

#[derive(Deserialize)]
struct OllamaTagsResponse {
    models: Vec<OllamaTagModel>,
}

#[derive(Deserialize)]
struct OllamaTagModel {
    name: String,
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
impl LlmProvider for OllamaProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Ollama
    }

    async fn list_models(&self) -> Result<Vec<ModelInfo>> {
        let v1_url = format!("{}/v1/models", self.base_url);
        if let Ok(resp) = self.client.get(&v1_url).send().await
            && resp.status().is_success()
            && let Ok(parsed) = resp.json::<OpenAiModelsResponse>().await
            && !parsed.data.is_empty()
        {
            return Ok(parsed
                .data
                .into_iter()
                .map(|m| ModelInfo {
                    name: m.id.clone(),
                    id: m.id,
                    context_length: None,
                })
                .collect());
        }

        let tags_url = format!("{}/api/tags", self.base_url);
        let resp = self
            .client
            .get(&tags_url)
            .send()
            .await
            .map_err(|e| ForgeError::Llm {
                provider: "ollama".into(),
                message: format!("request failed: {e}"),
            })?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(ForgeError::Llm {
                provider: "ollama".into(),
                message: format!("HTTP {status}: {body}"),
            });
        }

        let parsed: OllamaTagsResponse = resp.json().await.map_err(|e| ForgeError::Llm {
            provider: "ollama".into(),
            message: format!("invalid /api/tags JSON: {e}"),
        })?;

        Ok(parsed
            .models
            .into_iter()
            .map(|m| ModelInfo {
                name: m.name.clone(),
                id: m.name,
                context_length: None,
            })
            .collect())
    }

    async fn complete_text(&self, req: &CompletionRequest) -> Result<String> {
        let url = format!("{}/v1/chat/completions", self.base_url);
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
        if req.json_schema.is_some() {
            body["response_format"] = json!({ "type": "json_object" });
        }

        let resp = self
            .client
            .post(&url)
            .json(&body)
            .send()
            .await
            .map_err(|e| ForgeError::Llm {
                provider: "ollama".into(),
                message: format!("request failed: {e}"),
            })?;

        if !resp.status().is_success() {
            let status = resp.status();
            let err_body = resp.text().await.unwrap_or_default();
            return Err(ForgeError::Llm {
                provider: "ollama".into(),
                message: format!("HTTP {status}: {err_body}"),
            });
        }

        let parsed: ChatCompletionResponse = resp.json().await.map_err(|e| ForgeError::Llm {
            provider: "ollama".into(),
            message: format!("invalid completion JSON: {e}"),
        })?;

        parsed
            .choices
            .into_iter()
            .next()
            .and_then(|c| c.message.content)
            .ok_or_else(|| ForgeError::Llm {
                provider: "ollama".into(),
                message: "empty choices in completion response".into(),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn ollama_lists_models_and_completes_without_api_key() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let base = format!("http://{addr}");

        tokio::spawn(async move {
            let bodies = [
                r#"{"data":[{"id":"qwen2.5:14b"},{"id":"llama3.2:latest"}]}"#,
                r#"{"choices":[{"message":{"content":"OK"}}]}"#,
            ];
            for body in bodies {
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

        let provider = OllamaProvider::new(base, 10);
        let models = provider.list_models().await.unwrap();
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].id, "qwen2.5:14b");

        let reply = provider
            .complete_text(&CompletionRequest {
                model: "qwen2.5:14b".into(),
                system_prompt: "sys".into(),
                user_prompt: "Reply with OK.".into(),
                temperature: Some(0.0),
                max_tokens: Some(16),
                json_schema: None,
                schema_name: None,
            })
            .await
            .unwrap();
        assert_eq!(reply, "OK");
    }
}
