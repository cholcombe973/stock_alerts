use crate::error::AppError;

const TELEGRAM_API: &str = "https://api.telegram.org";

/// Send a plain-text message via Telegram Bot API.
pub async fn send(bot_token: &str, chat_id: &str, text: &str) -> Result<(), AppError> {
    let url = format!("{}/bot{}/sendMessage", TELEGRAM_API, bot_token);

    let client = reqwest::Client::new();
    let response = client
        .post(&url)
        .json(&serde_json::json!({
            "chat_id": chat_id,
            "text": text,
            "parse_mode": "HTML",
        }))
        .send()
        .await?;

    if !response.status().is_success() {
        let status = response.status().as_u16();
        let body = response.text().await.unwrap_or_default();
        return Err(AppError::Api {
            code: status as i32,
            message: format!("Telegram API error: {}", body),
        });
    }
    Ok(())
}
