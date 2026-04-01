use colored::Colorize;

use crate::api::ETradeClient;
use crate::auth::TokenStore;
use crate::config::{AlertsFile, AppConfig};
use crate::engine::runner::AlertEngine;
use crate::error::AppError;
use crate::notify::Notifier;

pub async fn run(config_path: &str, app_config: &AppConfig, base_url: &str) -> Result<(), AppError> {
    // Load and validate config
    let content = std::fs::read_to_string(config_path)
        .map_err(|e| AppError::Config(format!("Cannot read {}: {}", config_path, e)))?;
    let alerts_file: AlertsFile = toml::from_str(&content)?;

    let enabled_count = alerts_file.alerts.iter().filter(|a| a.enabled).count();
    println!(
        "{} Loaded {} alert(s) ({} enabled) from {}",
        "✓".green(),
        alerts_file.alerts.len(),
        enabled_count,
        config_path
    );

    // Load access token
    let store = TokenStore::default_path();
    let token = store
        .load_valid(&app_config.consumer_key)?
        .ok_or(AppError::NotAuthenticated)?;

    let mut client = ETradeClient::new(
        &app_config.consumer_key,
        &app_config.consumer_secret,
        base_url,
    )?;
    client.access_token = Some(token);

    let log_file = alerts_file.log_file.clone();
    let notifier = Notifier::new(app_config.clone(), log_file);

    let mut engine = AlertEngine::new(alerts_file, client, notifier);
    engine.run().await
}
