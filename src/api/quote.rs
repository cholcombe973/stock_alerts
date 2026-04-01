use crate::api::client::ETradeClient;
use crate::api::models::{QuoteData, QuoteResponse};
use crate::error::AppError;

impl ETradeClient {
    /// Fetch quotes for the given symbols (comma-separated, max 25 per call).
    /// Returns the list of QuoteData entries.
    pub async fn get_quotes(&self, symbols: &str) -> Result<Vec<QuoteData>, AppError> {
        let path = format!("/v1/market/quote/{}", symbols);
        let body = self.signed_get(&path, &[]).await?;

        let parsed: QuoteResponse = serde_json::from_str(&body).map_err(|e| {
            AppError::Api {
                code: -1,
                message: format!("Quote parse error: {}. Body: {}", e, &body[..body.len().min(500)]),
            }
        })?;

        Ok(parsed.quote_response.quote_data.unwrap_or_default())
    }

    /// Fetch quotes for a list of symbols, chunking into batches of 25.
    pub async fn get_quotes_batch(&self, symbols: &[String]) -> Result<Vec<QuoteData>, AppError> {
        let mut all = Vec::new();
        for chunk in symbols.chunks(25) {
            let joined = chunk.join(",");
            let mut quotes = self.get_quotes(&joined).await?;
            all.append(&mut quotes);
        }
        Ok(all)
    }
}
