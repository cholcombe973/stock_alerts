use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("TOML parse error: {0}")]
    Toml(#[from] toml::de::Error),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("OAuth error: {0}")]
    OAuth(String),

    #[error("API error (code {code}): {message}")]
    Api { code: i32, message: String },

    #[error("Config error: {0}")]
    Config(String),

    #[error("No access token. Run `stock-alerts auth` first.")]
    NotAuthenticated,

    #[error("Access token expired. Run `stock-alerts auth` to re-authenticate.")]
    TokenExpired,
}
