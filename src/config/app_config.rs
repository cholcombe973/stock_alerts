use crate::error::AppError;

/// Loaded from environment variables / .env file.
#[derive(Debug, Clone)]
pub struct AppConfig {
    pub consumer_key: String,
    pub consumer_secret: String,
    pub telegram_bot_token: Option<String>,
    pub telegram_chat_id: Option<String>,
}

impl AppConfig {
    pub fn from_env() -> Result<Self, AppError> {
        let consumer_key = std::env::var("ETRADE_CONSUMER_KEY").map_err(|_| {
            AppError::Config("ETRADE_CONSUMER_KEY not set. Check your .env file.".into())
        })?;
        let consumer_secret = std::env::var("ETRADE_CONSUMER_SECRET").map_err(|_| {
            AppError::Config("ETRADE_CONSUMER_SECRET not set. Check your .env file.".into())
        })?;
        let telegram_bot_token = std::env::var("TELEGRAM_BOT_TOKEN").ok();
        let telegram_chat_id = std::env::var("TELEGRAM_CHAT_ID").ok();

        Ok(Self {
            consumer_key,
            consumer_secret,
            telegram_bot_token,
            telegram_chat_id,
        })
    }
}
