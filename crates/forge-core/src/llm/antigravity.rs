use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use async_trait::async_trait;
use serde::Deserialize;
use tokio::process::Command;

use crate::error::{ForgeError, Result};
use crate::llm::detect::find_agy_binary;
use crate::llm::{CompletionRequest, LlmProvider, ModelInfo, ProviderKind};

pub struct AntigravityProvider {
    binary_path: String,
    use_stream_json: bool,
    timeout_secs: u64,
}

impl Default for AntigravityProvider {
    fn default() -> Self {
        Self::new(None, false)
    }
}

impl AntigravityProvider {
    pub fn new(binary_override: Option<String>, use_stream_json: bool) -> Self {
        Self::with_timeout(binary_override, use_stream_json, 90)
    }

    pub fn with_timeout(
        binary_override: Option<String>,
        use_stream_json: bool,
        timeout_secs: u64,
    ) -> Self {
        let binary_path = match binary_override.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(explicit) => explicit.to_string(),
            None => find_agy_binary(None)
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|| "agy".to_string()),
        };
        Self {
            binary_path,
            use_stream_json,
            timeout_secs: timeout_secs.max(5),
        }
    }

    pub fn binary_path(&self) -> &str {
        &self.binary_path
    }
}

#[derive(Deserialize)]
struct AgyJsonOutput {
    #[serde(default)]
    result: Option<String>,
    #[serde(default)]
    response: Option<String>,
    #[serde(default)]
    content: Option<String>,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    is_error: Option<bool>,
    #[serde(default)]
    error: Option<String>,
}

#[derive(Deserialize)]
struct AgyModelsItem {
    id: String,
    #[serde(default)]
    name: Option<String>,
}

pub fn parse_agy_models_output(text: &str) -> Vec<ModelInfo> {
    if let Ok(items) = serde_json::from_str::<Vec<AgyModelsItem>>(text) {
        return items
            .into_iter()
            .map(|m| ModelInfo {
                name: m.name.unwrap_or_else(|| m.id.clone()),
                id: m.id,
                context_length: None,
            })
            .collect();
    }
    let models: Vec<ModelInfo> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("Available") && !l.starts_with("---"))
        .map(|l| {
            let id = l.split_whitespace().next().unwrap_or(l).to_string();
            ModelInfo {
                name: l.to_string(),
                id,
                context_length: None,
            }
        })
        .collect();
    if models.is_empty() {
        default_agy_models()
    } else {
        models
    }
}

/// Parse `agy --output-format json` or NDJSON `stream-json` stdout into the final text payload.
pub fn parse_agy_stdout(stdout: &str, stream_json: bool) -> Result<String> {
    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        return Err(ForgeError::Llm {
            provider: "antigravity".into(),
            message: "agy returned empty output".into(),
        });
    }

    if stream_json {
        let mut last_text: Option<String> = None;
        let mut delta_acc = String::new();
        for line in trimmed.lines().map(str::trim).filter(|l| !l.is_empty()) {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(line) {
                if val.get("is_error").and_then(|v| v.as_bool()) == Some(true) {
                    let msg = val
                        .get("error")
                        .or_else(|| val.get("result"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("agy reported an error");
                    return Err(ForgeError::Llm {
                        provider: "antigravity".into(),
                        message: msg.to_string(),
                    });
                }
                if let Some(res) = val
                    .get("result")
                    .or_else(|| val.get("response"))
                    .and_then(|v| v.as_str())
                {
                    last_text = Some(res.to_string());
                } else if let Some(delta) = val
                    .get("delta")
                    .or_else(|| val.get("content"))
                    .and_then(|v| v.as_str())
                {
                    delta_acc.push_str(delta);
                }
            }
        }
        if let Some(final_res) = last_text {
            return Ok(final_res);
        }
        if !delta_acc.is_empty() {
            return Ok(delta_acc);
        }
    }

    if let Ok(parsed) = serde_json::from_str::<AgyJsonOutput>(trimmed) {
        if parsed.is_error == Some(true) {
            return Err(ForgeError::Llm {
                provider: "antigravity".into(),
                message: parsed
                    .error
                    .or(parsed.result)
                    .unwrap_or_else(|| "agy returned error".into()),
            });
        }
        if let Some(text) = parsed
            .result
            .or(parsed.response)
            .or(parsed.content)
            .or(parsed.text)
        {
            return Ok(text);
        }
    }

    Ok(trimmed.to_string())
}

#[async_trait]
impl LlmProvider for AntigravityProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Antigravity
    }

    async fn list_models(&self) -> Result<Vec<ModelInfo>> {
        let run = |args: &[&str]| {
            let mut cmd = Command::new(&self.binary_path);
            cmd.args(args)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            #[cfg(target_os = "windows")]
            {
                const CREATE_NO_WINDOW: u32 = 0x0800_0000;
                cmd.creation_flags(CREATE_NO_WINDOW);
            }
            async move {
                tokio::time::timeout(Duration::from_secs(4), cmd.output())
                    .await
                    .map_err(|_| ForgeError::Llm {
                        provider: "antigravity".into(),
                        message: "agy models timed out".into(),
                    })?
                    .map_err(|e| ForgeError::Llm {
                        provider: "antigravity".into(),
                        message: format!("failed to execute '{}': {e}", self.binary_path),
                    })
            }
        };

        let out = match run(&["models", "--output-format", "json"]).await {
            Ok(o) if o.status.success() => o,
            Ok(_) => run(&["models"]).await?,
            Err(e) => return Err(e),
        };

        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            return Ok(parse_agy_models_output(&text));
        }
        let stderr = String::from_utf8_lossy(&out.stderr);
        if stderr.to_lowercase().contains("auth") || stderr.to_lowercase().contains("login") {
            return Err(ForgeError::Llm {
                provider: "antigravity".into(),
                message: format!("agy CLI is not authenticated: {stderr}"),
            });
        }
        Ok(default_agy_models())
    }

    async fn complete_text(&self, req: &CompletionRequest) -> Result<String> {
        let combined_prompt = format!(
            "SYSTEM INSTRUCTIONS:\n{}\n\nUSER TASK:\n{}",
            req.system_prompt, req.user_prompt
        );

        let mut cmd = Command::new(&self.binary_path);
        cmd.arg("-p")
            .arg(&combined_prompt)
            .arg("--disable-slash-commands")
            .arg("--output-format")
            .arg(if self.use_stream_json { "stream-json" } else { "json" })
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        #[cfg(target_os = "windows")]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        if !req.model.trim().is_empty() {
            cmd.arg("--model").arg(&req.model);
        }

        let mut _schema_temp: Option<PathBuf> = None;
        if let Some(schema) = &req.json_schema {
            let schema_str = serde_json::to_string(schema)?;
            cmd.arg("--json-schema").arg(schema_str);
        }

        let output = tokio::time::timeout(
            Duration::from_secs(self.timeout_secs),
            cmd.output(),
        )
        .await
        .map_err(|_| ForgeError::Llm {
            provider: "antigravity".into(),
            message: format!("agy CLI timed out after {}s", self.timeout_secs),
        })?
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                ForgeError::Llm {
                    provider: "antigravity".into(),
                    message: format!(
                        "Antigravity CLI '{}' not found. Ensure `agy` is installed and authenticated, or configure binary path override in Settings.",
                        self.binary_path
                    ),
                }
            } else {
                ForgeError::Llm {
                    provider: "antigravity".into(),
                    message: format!("failed to spawn '{}': {e}", self.binary_path),
                }
            }
        })?;

        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();

        if !output.status.success() {
            let lower = stderr.to_lowercase();
            let detail = if lower.contains("auth") || lower.contains("login") || lower.contains("credential") {
                format!("agy CLI appears unauthenticated (run `agy` to sign in): {stderr}")
            } else {
                format!(
                    "agy exited with {}: {}",
                    output.status,
                    if stderr.is_empty() { &stdout } else { &stderr }
                )
            };
            return Err(ForgeError::Llm {
                provider: "antigravity".into(),
                message: detail,
            });
        }

        parse_agy_stdout(&stdout, self.use_stream_json)
    }
}

pub fn default_agy_models() -> Vec<ModelInfo> {
    vec![
        ModelInfo {
            id: "gemini-2.5-pro".into(),
            name: "Gemini 2.5 Pro (agy)".into(),
            context_length: None,
        },
        ModelInfo {
            id: "gemini-2.5-flash".into(),
            name: "Gemini 2.5 Flash (agy)".into(),
            context_length: None,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_agy_json_and_stream_json_outputs() {
        let json_out = r#"{"result":"{\"status\":\"ok\"}","is_error":false}"#;
        assert_eq!(parse_agy_stdout(json_out, false).unwrap(), r#"{"status":"ok"}"#);

        let ndjson = "{\"type\":\"delta\",\"content\":\"{\\\"a\\\":\"}\n{\"type\":\"delta\",\"content\":\"1}\"}\n{\"type\":\"final\",\"result\":\"{\\\"a\\\":1}\"}";
        assert_eq!(parse_agy_stdout(ndjson, true).unwrap(), r#"{"a":1}"#);

        let err_ndjson = r#"{"is_error":true,"error":"not authenticated"}"#;
        let err = parse_agy_stdout(err_ndjson, true).unwrap_err();
        assert!(err.to_string().contains("not authenticated"));
    }

    #[tokio::test]
    async fn missing_binary_reports_clear_diagnostic() {
        let provider = AntigravityProvider::new(Some("nonexistent_agy_binary_xyz".into()), false);
        let err = provider
            .complete_text(&CompletionRequest {
                model: "default".into(),
                system_prompt: "sys".into(),
                user_prompt: "hi".into(),
                temperature: None,
                max_tokens: None,
                json_schema: None,
                schema_name: None,
            })
            .await
            .unwrap_err();
        assert!(err.to_string().contains("not found"));
    }
}
