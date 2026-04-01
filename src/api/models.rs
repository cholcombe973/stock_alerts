use serde::Deserialize;

/// Top-level envelope from GET /v1/market/quote/{symbols}
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct QuoteResponse {
    pub quote_response: QuoteResponseInner,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct QuoteResponseInner {
    pub quote_data: Option<Vec<QuoteData>>,
    pub messages: Option<ApiMessages>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(rename_all = "PascalCase")]
pub struct QuoteData {
    pub all: Option<AllQuoteDetails>,
    pub intraday: Option<IntradayDetails>,
    pub product: Product,
    pub date_time: Option<i64>,
    pub date_time_utc: Option<i64>,
}

/// Default quote detail fields (no detailFlag or detailFlag=ALL)
#[derive(Debug, Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct AllQuoteDetails {
    pub last_trade: f64,
    pub bid: f64,
    pub ask: f64,
    pub volume: i64,
    pub average_volume: f64,
    pub net_change: f64,
    pub net_percent_change: f64,
    /// Today's open price — reliable only after 9:30 ET
    pub open: f64,
    pub previous_close: f64,
    pub high: f64,
    pub low: f64,
    pub week52_high: Option<f64>,
    pub week52_low: Option<f64>,
}

/// Fields from detailFlag=INTRADAY
#[derive(Debug, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct IntradayDetails {
    pub offset_shrink: Option<f64>,
    pub total_volume: Option<i64>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(rename_all = "PascalCase")]
pub struct Product {
    pub symbol: String,
    pub security_type: Option<String>,
    pub exchange: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ApiMessages {
    pub message: Option<Vec<ApiMessage>>,
}

#[derive(Debug, Deserialize)]
pub struct ApiMessage {
    pub description: Option<String>,
    pub code: Option<i32>,
    #[serde(rename = "type")]
    pub message_type: Option<String>,
}
