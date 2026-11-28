use forge_core::error::ForgeError;
use serde::ser::SerializeStruct;
use serde::{Serialize, Serializer};
use thiserror::Error;

/// Structured IPC error returned to the React frontend as `{ kind, message }`.
#[derive(Debug, Error)]
pub enum AppError {
    #[error("{0}")]
    Core(#[from] ForgeError),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("validation: {0}")]
    Validation(String),

    #[error("tauri error: {0}")]
    Tauri(String),
}

impl AppError {
    pub fn kind(&self) -> &'static str {
        match self {
            AppError::Core(err) => match err {
                ForgeError::Database(_) => "Database",
                ForgeError::Migration(_) => "Migration",
                ForgeError::Io(_) => "Io",
                ForgeError::Yaml(_) => "Yaml",
                ForgeError::Json(_) => "Json",
                ForgeError::Validation(_) => "Validation",
                ForgeError::NotFound(_) => "NotFound",
                ForgeError::SecretStore(_) => "SecretStore",
                ForgeError::Llm { .. } => "Llm",
                ForgeError::Render(_) => "Render",
                ForgeError::Import(_) => "Import",
            },
            AppError::Io(_) => "Io",
            AppError::Validation(_) => "Validation",
            AppError::Tauri(_) => "Tauri",
        }
    }
}

impl From<tauri::Error> for AppError {
    fn from(value: tauri::Error) -> Self {
        AppError::Tauri(value.to_string())
    }
}

impl Serialize for AppError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let mut st = serializer.serialize_struct("AppError", 2)?;
        st.serialize_field("kind", self.kind())?;
        st.serialize_field("message", &self.to_string())?;
        st.end()
    }
}

pub type AppResult<T> = std::result::Result<T, AppError>;
