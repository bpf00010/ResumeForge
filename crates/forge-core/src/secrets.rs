use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use crate::error::{ForgeError, Result};

/// Service identifier registered in Windows Credential Manager.
pub const KEYRING_SERVICE: &str = "ResumeForge";

/// Known secret keys (never persisted to SQLite or plaintext config).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SecretKey {
    OpenRouterApiKey,
    OpenWebUiApiKey,
}

impl SecretKey {
    pub fn as_account_name(&self) -> &'static str {
        match self {
            SecretKey::OpenRouterApiKey => "openrouter_api_key",
            SecretKey::OpenWebUiApiKey => "openwebui_api_key",
        }
    }
}

/// Abstract secret store so tests can swap in an in-memory store without touching
/// Windows Credential Manager.
pub trait SecretStore: Send + Sync {
    fn get_secret(&self, key: SecretKey) -> Result<Option<String>>;
    fn set_secret(&self, key: SecretKey, value: &str) -> Result<()>;
    fn delete_secret(&self, key: SecretKey) -> Result<()>;
}

/// OS Credential Manager implementation backed by `keyring`.
#[derive(Debug, Default, Clone)]
pub struct KeyringSecretStore {
    service: String,
}

impl KeyringSecretStore {
    pub fn new() -> Self {
        Self {
            service: KEYRING_SERVICE.to_string(),
        }
    }

    pub fn with_service(service: impl Into<String>) -> Self {
        Self {
            service: service.into(),
        }
    }
}

impl SecretStore for KeyringSecretStore {
    fn get_secret(&self, key: SecretKey) -> Result<Option<String>> {
        let entry = keyring::Entry::new(&self.service, key.as_account_name())
            .map_err(|e| ForgeError::SecretStore(e.to_string()))?;
        match entry.get_password() {
            Ok(secret) => {
                if secret.is_empty() {
                    Ok(None)
                } else {
                    Ok(Some(secret))
                }
            }
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(ForgeError::SecretStore(e.to_string())),
        }
    }

    fn set_secret(&self, key: SecretKey, value: &str) -> Result<()> {
        let entry = keyring::Entry::new(&self.service, key.as_account_name())
            .map_err(|e| ForgeError::SecretStore(e.to_string()))?;
        entry
            .set_password(value)
            .map_err(|e| ForgeError::SecretStore(e.to_string()))
    }

    fn delete_secret(&self, key: SecretKey) -> Result<()> {
        let entry = keyring::Entry::new(&self.service, key.as_account_name())
            .map_err(|e| ForgeError::SecretStore(e.to_string()))?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(ForgeError::SecretStore(e.to_string())),
        }
    }
}

/// Thread-safe in-memory secret store for tests and headless dry runs.
#[derive(Debug, Default, Clone)]
pub struct MemorySecretStore {
    inner: Arc<Mutex<HashMap<SecretKey, String>>>,
}

impl MemorySecretStore {
    pub fn new() -> Self {
        Self::default()
    }
}

impl SecretStore for MemorySecretStore {
    fn get_secret(&self, key: SecretKey) -> Result<Option<String>> {
        let guard = self
            .inner
            .lock()
            .map_err(|_| ForgeError::SecretStore("mutex poisoned".into()))?;
        Ok(guard.get(&key).cloned())
    }

    fn set_secret(&self, key: SecretKey, value: &str) -> Result<()> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| ForgeError::SecretStore("mutex poisoned".into()))?;
        if value.is_empty() {
            guard.remove(&key);
        } else {
            guard.insert(key, value.to_string());
        }
        Ok(())
    }

    fn delete_secret(&self, key: SecretKey) -> Result<()> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| ForgeError::SecretStore("mutex poisoned".into()))?;
        guard.remove(&key);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_secret_store_crud() {
        let store = MemorySecretStore::new();
        assert_eq!(store.get_secret(SecretKey::OpenRouterApiKey).unwrap(), None);
        store
            .set_secret(SecretKey::OpenRouterApiKey, "sk-or-test")
            .unwrap();
        assert_eq!(
            store.get_secret(SecretKey::OpenRouterApiKey).unwrap(),
            Some("sk-or-test".to_string())
        );
        store.delete_secret(SecretKey::OpenRouterApiKey).unwrap();
        assert_eq!(store.get_secret(SecretKey::OpenRouterApiKey).unwrap(), None);
    }
}
