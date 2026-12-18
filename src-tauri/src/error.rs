use std::fmt;

/// Internal error type shared by Screen Assist modules.
/// Tauri commands convert it to `String` at the boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppError {
    Unsupported,
    Message(String),
}

impl AppError {
    pub fn message(message: impl Into<String>) -> Self {
        Self::Message(message.into())
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported => {
                write!(f, "This feature is only available on Windows.")
            }
            Self::Message(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for AppError {}

impl From<AppError> for String {
    fn from(error: AppError) -> Self {
        error.to_string()
    }
}
