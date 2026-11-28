use thiserror::Error;

/// Unified error type for `forge-core`.
#[derive(Debug, Error)]
pub enum ForgeError {
    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),

    #[error("migration error: {0}")]
    Migration(#[from] rusqlite_migration::Error),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("yaml serialization error: {0}")]
    Yaml(#[from] serde_yaml::Error),

    #[error("json serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("validation error: {0}")]
    Validation(String),

    #[error("not found: {0}")]
    NotFound(String),

    #[error("secret store error: {0}")]
    SecretStore(String),

    #[error("llm provider '{provider}' error: {message}")]
    Llm { provider: String, message: String },

    #[error("typst render error: {0}")]
    Render(String),

    #[error("import parse error: {0}")]
    Import(String),
}

pub type Result<T> = std::result::Result<T, ForgeError>;
