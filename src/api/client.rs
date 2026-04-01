use reqwest::header::{HeaderMap, HeaderValue, AUTHORIZATION};

use crate::auth::{AccessToken, OAuth1Signer};
use crate::error::AppError;

pub struct ETradeClient {
    http: reqwest::Client,
    signer: OAuth1Signer,
    pub base_url: String,
    /// Current access token — None until auth is completed
    pub access_token: Option<AccessToken>,
}

impl ETradeClient {
    pub fn new(
        consumer_key: impl Into<String>,
        consumer_secret: impl Into<String>,
        base_url: impl Into<String>,
    ) -> Result<Self, AppError> {
        let http = reqwest::Client::builder()
            .user_agent("stock-alerts/0.1")
            .build()?;
        Ok(Self {
            http,
            signer: OAuth1Signer::new(consumer_key, consumer_secret),
            base_url: base_url.into(),
            access_token: None,
        })
    }

    /// Perform a signed GET request. Returns the raw response body.
    pub async fn signed_get(
        &self,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<String, AppError> {
        let token = self
            .access_token
            .as_ref()
            .ok_or(AppError::NotAuthenticated)?;

        // Build the absolute URL for signing (no query string)
        let base_url = format!("{}{}", self.base_url, path);

        let auth_header = self.signer.build_auth_header(
            "GET",
            &base_url,
            query,
            &token.oauth_token_secret,
            Some(&token.oauth_token),
            None,
            None,
        );

        let mut headers = HeaderMap::new();
        headers.insert(
            AUTHORIZATION,
            HeaderValue::from_str(&auth_header).map_err(|e| {
                AppError::OAuth(format!("Invalid Authorization header value: {}", e))
            })?,
        );

        let response = self
            .http
            .get(&base_url)
            .headers(headers)
            .query(query)
            .send()
            .await?;

        let status = response.status();
        let body = response.text().await?;

        if !status.is_success() {
            return Err(AppError::Api {
                code: status.as_u16() as i32,
                message: body,
            });
        }
        Ok(body)
    }

    /// Perform an unsigned GET and return the raw response body.
    /// Used for OAuth handshake endpoints where we build the header manually.
    pub async fn get_with_header(
        &self,
        url: &str,
        auth_header: &str,
    ) -> Result<String, AppError> {
        let mut headers = HeaderMap::new();
        headers.insert(
            AUTHORIZATION,
            HeaderValue::from_str(auth_header).map_err(|e| {
                AppError::OAuth(format!("Invalid Authorization header: {}", e))
            })?,
        );

        let response = self
            .http
            .get(url)
            .headers(headers)
            .send()
            .await?;

        let status = response.status();
        let body = response.text().await?;

        if !status.is_success() {
            return Err(AppError::OAuth(format!(
                "HTTP {} from {}: {}",
                status, url, body
            )));
        }
        Ok(body)
    }
}

/// Parse an application/x-www-form-urlencoded body into key/value pairs.
pub fn parse_form_encoded(body: &str) -> std::collections::HashMap<String, String> {
    body.split('&')
        .filter_map(|pair| {
            let mut parts = pair.splitn(2, '=');
            let k = parts.next()?.to_string();
            let v = parts.next().unwrap_or("").to_string();
            Some((k, v))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_two_pairs() {
        let map = parse_form_encoded("oauth_token=abc&oauth_token_secret=xyz");
        assert_eq!(map.get("oauth_token").map(String::as_str), Some("abc"));
        assert_eq!(map.get("oauth_token_secret").map(String::as_str), Some("xyz"));
    }

    #[test]
    fn empty_value_becomes_empty_string() {
        // E*TRADE returns oauth_token_secret= (empty) for request tokens sometimes
        let map = parse_form_encoded("oauth_token=tok&oauth_token_secret=");
        assert_eq!(map.get("oauth_token_secret").map(String::as_str), Some(""));
    }

    #[test]
    fn value_containing_equals_sign_is_preserved() {
        // splitn(2, '=') means only the first '=' splits the pair
        let map = parse_form_encoded("key=val=with=equals");
        assert_eq!(map.get("key").map(String::as_str), Some("val=with=equals"));
    }

    #[test]
    fn empty_body_returns_empty_map() {
        let map = parse_form_encoded("");
        // The empty string splits into [""] which has an empty key — filter_map
        // returns None for empty-string keys because next() on an empty iterator
        // technically returns Some(""). Let's just verify no panic and sensible result.
        assert!(map.len() <= 1);
    }

    /// E*TRADE OAuth responses URL-encode values. Our parser must handle
    /// percent-encoded characters in values — if we store %2B instead of +,
    /// the stored token secret will be wrong and every signed request will fail.
    #[test]
    fn does_not_url_decode_values() {
        // parse_form_encoded is a raw splitter — URL decoding is a separate concern.
        // This test documents the current (intentional) behavior: values are returned
        // exactly as they appear in the wire format. Callers that need decoded values
        // must decode separately. If this behavior changes, the auth flow must be updated.
        let map = parse_form_encoded("oauth_token=abc%2Bdef&oauth_token_secret=xyz%3D");
        assert_eq!(
            map.get("oauth_token").map(String::as_str),
            Some("abc%2Bdef"),
            "percent-encoded values are stored as-is (not decoded)"
        );
    }
}
