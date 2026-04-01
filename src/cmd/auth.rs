/// OAuth 1.0a authorization flow for E*TRADE.
///
/// Flow:
///   1. GET /oauth/request_token → request token (form-encoded response)
///   2. Open browser: https://us.etrade.com/e/t/etws/authorize?key=...&token=...
///   3. User authorizes, receives a verifier code in the browser
///   4. GET /oauth/access_token with verifier → access token
///   5. Save access token to disk
use colored::Colorize;

use crate::api::client::{parse_form_encoded, ETradeClient};
use crate::auth::{
    token_store::{AccessToken, TokenStore},
    verifier::{open_browser, prompt_for_verifier},
    OAuth1Signer,
};
use crate::config::AppConfig;
use crate::error::AppError;

const REQUEST_TOKEN_PATH: &str = "/oauth/request_token";
const ACCESS_TOKEN_PATH: &str = "/oauth/access_token";
const AUTHORIZE_URL: &str = "https://us.etrade.com/e/t/etws/authorize";

pub async fn run(app_config: &AppConfig, base_url: &str) -> Result<(), AppError> {
    let signer = OAuth1Signer::new(&app_config.consumer_key, &app_config.consumer_secret);
    let client = ETradeClient::new(
        &app_config.consumer_key,
        &app_config.consumer_secret,
        base_url,
    )?;

    println!("{}", "Step 1: Requesting OAuth request token…".bold());

    // Step 1: Request token
    let request_token_url = format!("{}{}", base_url, REQUEST_TOKEN_PATH);
    let auth_header = signer.build_auth_header(
        "GET",
        &request_token_url,
        &[],
        "",         // token_secret is empty at this step
        None,       // no oauth_token yet
        None,       // no verifier yet
        Some("oob"), // CLI / out-of-band callback
    );

    let body = client.get_with_header(&request_token_url, &auth_header).await?;
    let params = parse_form_encoded(&body);

    let request_token = params
        .get("oauth_token")
        .ok_or_else(|| AppError::OAuth("Missing oauth_token in request_token response".into()))?
        .clone();
    let request_secret = params
        .get("oauth_token_secret")
        .ok_or_else(|| AppError::OAuth("Missing oauth_token_secret in request_token response".into()))?
        .clone();

    // Step 2: Open browser for user authorization
    let authorize_url = format!(
        "{}?key={}&token={}",
        AUTHORIZE_URL, app_config.consumer_key, request_token
    );
    println!(
        "\n{} {}",
        "Step 2: Opening browser for authorization:".bold(),
        authorize_url.blue()
    );
    open_browser(&authorize_url)?;

    // Step 3: Prompt user for verifier
    let verifier = prompt_for_verifier()?;

    println!("{}", "\nStep 3: Exchanging verifier for access token…".bold());

    // Step 4: Exchange verifier for access token
    let access_token_url = format!("{}{}", base_url, ACCESS_TOKEN_PATH);
    let auth_header = signer.build_auth_header(
        "GET",
        &access_token_url,
        &[],
        &request_secret,
        Some(&request_token),
        Some(&verifier),
        None,
    );

    let body = client.get_with_header(&access_token_url, &auth_header).await?;
    let params = parse_form_encoded(&body);

    let oauth_token = params
        .get("oauth_token")
        .ok_or_else(|| AppError::OAuth("Missing oauth_token in access_token response".into()))?
        .clone();
    let oauth_token_secret = params
        .get("oauth_token_secret")
        .ok_or_else(|| AppError::OAuth("Missing oauth_token_secret in access_token response".into()))?
        .clone();

    // Step 5: Save to disk
    let access_token = AccessToken {
        oauth_token,
        oauth_token_secret,
        acquired_at: chrono::Utc::now(),
        consumer_key: app_config.consumer_key.clone(),
    };

    let store = TokenStore::default_path();
    store.save(&access_token)?;

    println!(
        "\n{} Token saved to data/etrade_tokens.json",
        "✓ Authorized!".green().bold()
    );
    println!(
        "{}",
        "Note: E*TRADE tokens expire at midnight ET. Re-run `auth` each trading day.".dimmed()
    );
    Ok(())
}
