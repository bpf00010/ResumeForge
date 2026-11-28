use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use tokio::process::Command;

use crate::llm::antigravity::parse_agy_models_output;
use crate::llm::ollama::DEFAULT_OLLAMA_BASE_URL;
use crate::llm::openrouter::DEFAULT_OPENROUTER_BASE_URL;
use crate::llm::openwebui::DEFAULT_OPENWEBUI_BASE_URL;
use crate::llm::{ModelInfo, ProviderKind};
use crate::secrets::{SecretKey, SecretStore};
use crate::settings::AppSettings;

const PROBE_TIMEOUT_MS: u64 = 2000;
const SUBPROCESS_TIMEOUT_MS: u64 = 3000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderHealthStatus {
    Online,
    AuthRequired,
    NotConfigured,
    Offline,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectedProviderInfo {
    pub provider: ProviderKind,
    pub status: ProviderHealthStatus,
    pub status_label: String,
    pub detected_endpoint: Option<String>,
    pub version: Option<String>,
    pub models: Vec<ModelInfo>,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnvironmentScanResult {
    pub scanned_at: String,
    pub providers: Vec<DetectedProviderInfo>,
    pub recommended_provider: Option<ProviderKind>,
}

/// Probe all 4 LLM providers concurrently using short 2s-3s timeouts.
pub async fn detect_providers(
    settings: &AppSettings,
    secrets: Arc<dyn SecretStore>,
) -> EnvironmentScanResult {
    let openwebui_saved = settings
        .provider_profile(ProviderKind::OpenWebUi)
        .base_url
        .filter(|s| !s.trim().is_empty());
    let ollama_saved = settings
        .provider_profile(ProviderKind::Ollama)
        .base_url
        .filter(|s| !s.trim().is_empty());
    let agy_saved = settings
        .provider_profile(ProviderKind::Antigravity)
        .binary_path
        .filter(|s| !s.trim().is_empty());
    let openrouter_url = settings
        .provider_profile(ProviderKind::OpenRouter)
        .base_url
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_OPENROUTER_BASE_URL.to_string());

    let (owui, ollama, agy, openrouter) = tokio::join!(
        probe_openwebui(openwebui_saved, secrets.clone()),
        probe_ollama(ollama_saved),
        probe_antigravity(agy_saved),
        probe_openrouter(openrouter_url, secrets),
    );

    let providers = vec![owui, ollama, agy, openrouter];
    let recommended_provider = choose_recommended_provider(settings.active_provider, &providers);

    EnvironmentScanResult {
        scanned_at: Utc::now().to_rfc3339(),
        providers,
        recommended_provider,
    }
}

/// Keep the saved default provider if it is Online; otherwise surface the highest-priority
/// Online detected provider (`openwebui` -> `ollama` -> `antigravity` -> `openrouter`).
pub fn choose_recommended_provider(
    saved_active: ProviderKind,
    detected: &[DetectedProviderInfo],
) -> Option<ProviderKind> {
    if detected
        .iter()
        .any(|p| p.provider == saved_active && p.status == ProviderHealthStatus::Online)
    {
        return Some(saved_active);
    }

    for candidate in [
        ProviderKind::OpenWebUi,
        ProviderKind::Ollama,
        ProviderKind::Antigravity,
        ProviderKind::OpenRouter,
    ] {
        if detected
            .iter()
            .any(|p| p.provider == candidate && p.status == ProviderHealthStatus::Online)
        {
            return Some(candidate);
        }
    }
    None
}

async fn probe_openwebui(
    saved_url: Option<String>,
    secrets: Arc<dyn SecretStore>,
) -> DetectedProviderInfo {
    let client = short_http_client(PROBE_TIMEOUT_MS);
    let mut candidates = Vec::new();
    if let Some(u) = saved_url {
        candidates.push(u.trim_end_matches('/').to_string());
    }
    for fallback in [
        DEFAULT_OPENWEBUI_BASE_URL,
        "http://127.0.0.1:8080",
        "http://127.0.0.1:3000",
    ] {
        if !candidates.iter().any(|c| c == fallback) {
            candidates.push(fallback.to_string());
        }
    }

    let token = secrets
        .get_secret(SecretKey::OpenWebUiApiKey)
        .ok()
        .flatten();

    for base in candidates {
        let health_url = format!("{base}/health");
        let Ok(resp) = client.get(&health_url).send().await else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }

        // Reachable! Now probe /api/models with optional token
        let models_url = format!("{base}/api/models");
        let mut req = client.get(&models_url);
        if let Some(t) = &token {
            req = req.bearer_auth(t);
        }
        match req.send().await {
            Ok(mresp) if mresp.status() == reqwest::StatusCode::UNAUTHORIZED || mresp.status() == reqwest::StatusCode::FORBIDDEN => {
                return DetectedProviderInfo {
                    provider: ProviderKind::OpenWebUi,
                    status: ProviderHealthStatus::AuthRequired,
                    status_label: "Online — API Key Required".to_string(),
                    detected_endpoint: Some(base.clone()),
                    version: None,
                    models: vec![],
                    detail: format!("Open WebUI reachable at {base}, but /api/models returned HTTP {}", mresp.status()),
                };
            }
            Ok(mresp) if mresp.status().is_success() => {
                let models = parse_openai_models_json(mresp).await;
                let count = models.len();
                return DetectedProviderInfo {
                    provider: ProviderKind::OpenWebUi,
                    status: ProviderHealthStatus::Online,
                    status_label: format!("Online ({count} models)"),
                    detected_endpoint: Some(base.clone()),
                    version: None,
                    models,
                    detail: format!("Detected Open WebUI at {base} with {count} models"),
                };
            }
            _ => {
                return DetectedProviderInfo {
                    provider: ProviderKind::OpenWebUi,
                    status: ProviderHealthStatus::AuthRequired,
                    status_label: "Online — Check Auth/API".to_string(),
                    detected_endpoint: Some(base.clone()),
                    version: None,
                    models: vec![],
                    detail: format!("Health check passed at {base}, but /api/models failed"),
                };
            }
        }
    }

    DetectedProviderInfo {
        provider: ProviderKind::OpenWebUi,
        status: ProviderHealthStatus::Offline,
        status_label: "Offline".to_string(),
        detected_endpoint: None,
        version: None,
        models: vec![],
        detail: "No Open WebUI instance responded on saved URL or ports 12000, 8080, 3000".to_string(),
    }
}

#[derive(Deserialize)]
struct OllamaVersionResp {
    version: Option<String>,
}

#[derive(Deserialize)]
struct OllamaTagsResp {
    models: Vec<OllamaTag>,
}

#[derive(Deserialize)]
struct OllamaTag {
    name: String,
}

async fn probe_ollama(saved_url: Option<String>) -> DetectedProviderInfo {
    let client = short_http_client(PROBE_TIMEOUT_MS);
    let base = saved_url
        .unwrap_or_else(|| DEFAULT_OLLAMA_BASE_URL.to_string())
        .trim_end_matches('/')
        .to_string();

    let ver_url = format!("{base}/api/version");
    let Ok(vresp) = client.get(&ver_url).send().await else {
        return DetectedProviderInfo {
            provider: ProviderKind::Ollama,
            status: ProviderHealthStatus::Offline,
            status_label: "Offline".to_string(),
            detected_endpoint: None,
            version: None,
            models: vec![],
            detail: format!("Ollama not reachable at {base}"),
        };
    };

    if !vresp.status().is_success() {
        return DetectedProviderInfo {
            provider: ProviderKind::Ollama,
            status: ProviderHealthStatus::Offline,
            status_label: "Offline".to_string(),
            detected_endpoint: None,
            version: None,
            models: vec![],
            detail: format!("Ollama version check returned HTTP {}", vresp.status()),
        };
    }

    let version = vresp
        .json::<OllamaVersionResp>()
        .await
        .ok()
        .and_then(|v| v.version);

    let mut models = if let Ok(r) = client.get(format!("{base}/v1/models")).send().await
        && r.status().is_success()
    {
        parse_openai_models_json(r).await
    } else {
        vec![]
    };

    if models.is_empty()
        && let Ok(r) = client.get(format!("{base}/api/tags")).send().await
        && r.status().is_success()
        && let Ok(tags) = r.json::<OllamaTagsResp>().await
    {
        models = tags
            .models
            .into_iter()
            .map(|m| ModelInfo {
                name: m.name.clone(),
                id: m.name,
                context_length: None,
            })
            .collect();
    }

    let count = models.len();
    DetectedProviderInfo {
        provider: ProviderKind::Ollama,
        status: ProviderHealthStatus::Online,
        status_label: format!("Online ({count} models)"),
        detected_endpoint: Some(base.clone()),
        version: version.clone(),
        models,
        detail: format!(
            "Ollama {} at {base} ({count} models)",
            version.as_deref().unwrap_or("ready")
        ),
    }
}

async fn probe_antigravity(saved_bin: Option<String>) -> DetectedProviderInfo {
    let Some(resolved_bin) = find_agy_binary(saved_bin.as_deref()) else {
        return DetectedProviderInfo {
            provider: ProviderKind::Antigravity,
            status: ProviderHealthStatus::Offline,
            status_label: "Offline".to_string(),
            detected_endpoint: None,
            version: None,
            models: vec![],
            detail: "agy binary not found in override path, PATH, ~/.local/bin, or %LOCALAPPDATA%\\Programs\\Antigravity".to_string(),
        };
    };

    let bin_str = resolved_bin.to_string_lossy().to_string();
    let version = run_agy_command(&bin_str, &["--version"]).await.ok();

    let models_res = match run_agy_command(&bin_str, &["models", "--output-format", "json"]).await {
        Ok(out) => Ok(out),
        Err(_) => run_agy_command(&bin_str, &["models"]).await,
    };

    match models_res {
        Ok(raw) => {
            let models = parse_agy_models_output(&raw);
            let count = models.len();
            DetectedProviderInfo {
                provider: ProviderKind::Antigravity,
                status: ProviderHealthStatus::Online,
                status_label: format!("Online ({count} models)"),
                detected_endpoint: Some(bin_str.clone()),
                version,
                models,
                detail: format!("Detected agy at {bin_str}"),
            }
        }
        Err(err_msg) => {
            let lower = err_msg.to_lowercase();
            let auth = lower.contains("auth") || lower.contains("login") || lower.contains("sign in");
            DetectedProviderInfo {
                provider: ProviderKind::Antigravity,
                status: if auth {
                    ProviderHealthStatus::AuthRequired
                } else {
                    ProviderHealthStatus::Online
                },
                status_label: if auth {
                    "Auth Required".to_string()
                } else {
                    "Online (CLI ready)".to_string()
                },
                detected_endpoint: Some(bin_str.clone()),
                version,
                models: vec![],
                detail: err_msg,
            }
        }
    }
}

async fn run_agy_command(bin: &str, args: &[&str]) -> std::result::Result<String, String> {
    let mut cmd = Command::new(bin);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(target_os = "windows")]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let fut = cmd.output();
    let out = tokio::time::timeout(Duration::from_millis(SUBPROCESS_TIMEOUT_MS), fut)
        .await
        .map_err(|_| format!("timed out running {bin} {:?}", args))?
        .map_err(|e| format!("failed spawning {bin}: {e}"))?;

    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if out.status.success() {
        Ok(if stdout.is_empty() { stderr } else { stdout })
    } else {
        Err(if stderr.is_empty() { stdout } else { stderr })
    }
}

pub fn find_agy_binary(saved_override: Option<&str>) -> Option<PathBuf> {
    if let Some(ovr) = saved_override {
        let trimmed = ovr.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed);
            if p.is_file() {
                return Some(p);
            }
        }
    }

    let names = if cfg!(target_os = "windows") {
        vec!["agy.exe", "agy.cmd", "agy.bat", "agy"]
    } else {
        vec!["agy"]
    };

    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            for name in &names {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }

    let mut extra_dirs = Vec::new();
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        extra_dirs.push(PathBuf::from(home).join(".local").join("bin"));
    }
    if let Some(local_app) = std::env::var_os("LOCALAPPDATA") {
        extra_dirs.push(PathBuf::from(local_app).join("Programs").join("Antigravity"));
    }

    for dir in extra_dirs {
        for name in &names {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    None
}

async fn probe_openrouter(base_url: String, secrets: Arc<dyn SecretStore>) -> DetectedProviderInfo {
    let key = match secrets.get_secret(SecretKey::OpenRouterApiKey) {
        Ok(Some(k)) if !k.trim().is_empty() => k,
        _ => {
            return DetectedProviderInfo {
                provider: ProviderKind::OpenRouter,
                status: ProviderHealthStatus::NotConfigured,
                status_label: "Not Configured".to_string(),
                detected_endpoint: Some(base_url),
                version: None,
                models: vec![],
                detail: "No OpenRouter API key saved in Windows Credential Manager".to_string(),
            };
        }
    };

    let client = short_http_client(3000);
    let url = format!("{}/models", base_url.trim_end_matches('/'));
    match client.get(&url).bearer_auth(key).send().await {
        Ok(resp) if resp.status() == reqwest::StatusCode::UNAUTHORIZED || resp.status() == reqwest::StatusCode::FORBIDDEN => {
            DetectedProviderInfo {
                provider: ProviderKind::OpenRouter,
                status: ProviderHealthStatus::AuthRequired,
                status_label: "Auth Required (Invalid Key)".to_string(),
                detected_endpoint: Some(base_url),
                version: None,
                models: vec![],
                detail: format!("OpenRouter rejected saved API key (HTTP {})", resp.status()),
            }
        }
        Ok(resp) if resp.status().is_success() => {
            let models = parse_openai_models_json(resp).await;
            let count = models.len();
            DetectedProviderInfo {
                provider: ProviderKind::OpenRouter,
                status: ProviderHealthStatus::Online,
                status_label: format!("Online ({count} models)"),
                detected_endpoint: Some(base_url),
                version: None,
                models,
                detail: format!("OpenRouter authenticated ({count} models)"),
            }
        }
        Ok(resp) => DetectedProviderInfo {
            provider: ProviderKind::OpenRouter,
            status: ProviderHealthStatus::Offline,
            status_label: "Offline".to_string(),
            detected_endpoint: Some(base_url),
            version: None,
            models: vec![],
            detail: format!("OpenRouter returned HTTP {}", resp.status()),
        },
        Err(e) => DetectedProviderInfo {
            provider: ProviderKind::OpenRouter,
            status: ProviderHealthStatus::Offline,
            status_label: "Offline".to_string(),
            detected_endpoint: Some(base_url),
            version: None,
            models: vec![],
            detail: format!("OpenRouter unreachable: {e}"),
        },
    }
}

#[derive(Deserialize)]
struct ModelsListEnvelope {
    data: Vec<ModelsListItem>,
}

#[derive(Deserialize)]
struct ModelsListItem {
    id: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    context_length: Option<u64>,
}

async fn parse_openai_models_json(resp: reqwest::Response) -> Vec<ModelInfo> {
    let Ok(parsed) = resp.json::<ModelsListEnvelope>().await else {
        return vec![];
    };
    parsed
        .data
        .into_iter()
        .map(|m| ModelInfo {
            name: m.name.unwrap_or_else(|| m.id.clone()),
            id: m.id,
            context_length: m.context_length,
        })
        .collect()
}

fn short_http_client(timeout_ms: u64) -> Client {
    Client::builder()
        .timeout(Duration::from_millis(timeout_ms))
        .build()
        .unwrap_or_else(|_| Client::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::MemorySecretStore;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn detect_openwebui_and_ollama_against_local_mock_servers() {
        let owui_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let owui_addr = owui_listener.local_addr().unwrap();
        tokio::spawn(async move {
            for body in [r#"{"status":true}"#, r#"{"data":[{"id":"qwen2.5:14b","name":"Qwen 2.5"}]}"#] {
                let (mut s, _) = owui_listener.accept().await.unwrap();
                let mut buf = [0u8; 2048];
                let _ = s.read(&mut buf).await;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                s.write_all(resp.as_bytes()).await.unwrap();
            }
        });

        let ollama_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let ollama_addr = ollama_listener.local_addr().unwrap();
        tokio::spawn(async move {
            for body in [r#"{"version":"0.6.2"}"#, r#"{"data":[{"id":"llama3.2:latest"}]}"#] {
                let (mut s, _) = ollama_listener.accept().await.unwrap();
                let mut buf = [0u8; 2048];
                let _ = s.read(&mut buf).await;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                s.write_all(resp.as_bytes()).await.unwrap();
            }
        });

        let secrets = Arc::new(MemorySecretStore::new());
        let owui = probe_openwebui(Some(format!("http://{owui_addr}")), secrets.clone()).await;
        assert_eq!(owui.status, ProviderHealthStatus::Online);
        assert_eq!(owui.models.len(), 1);

        let ollama = probe_ollama(Some(format!("http://{ollama_addr}"))).await;
        assert_eq!(ollama.status, ProviderHealthStatus::Online);
        assert_eq!(ollama.version.as_deref(), Some("0.6.2"));
        assert_eq!(ollama.models[0].id, "llama3.2:latest");

        let or_unconfigured = probe_openrouter("https://openrouter.ai/api/v1".into(), secrets).await;
        assert_eq!(or_unconfigured.status, ProviderHealthStatus::NotConfigured);
    }

    #[test]
    fn smart_default_picks_online_provider_when_saved_is_offline() {
        let detected = vec![
            DetectedProviderInfo {
                provider: ProviderKind::OpenRouter,
                status: ProviderHealthStatus::NotConfigured,
                status_label: "Not Configured".into(),
                detected_endpoint: None,
                version: None,
                models: vec![],
                detail: String::new(),
            },
            DetectedProviderInfo {
                provider: ProviderKind::Ollama,
                status: ProviderHealthStatus::Online,
                status_label: "Online (2 models)".into(),
                detected_endpoint: Some("http://127.0.0.1:11434".into()),
                version: Some("0.6.0".into()),
                models: vec![],
                detail: String::new(),
            },
        ];
        assert_eq!(
            choose_recommended_provider(ProviderKind::OpenRouter, &detected),
            Some(ProviderKind::Ollama)
        );
    }
}
