use colored::Colorize;

use crate::api::ETradeClient;
use crate::auth::TokenStore;
use crate::config::AppConfig;
use crate::error::AppError;
use crate::notify::terminal::print_quote;

pub async fn run(symbol: &str, app_config: &AppConfig, base_url: &str) -> Result<(), AppError> {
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

    let quotes = client.get_quotes(symbol).await?;

    if quotes.is_empty() {
        println!("{} No data returned for symbol '{}'", "✗".red(), symbol);
        return Ok(());
    }

    println!("\n{}", "Quote".bold().underline());
    for q in &quotes {
        let sym = &q.product.symbol;
        if let Some(details) = &q.all {
            print_quote(sym, details.last_trade, details.net_percent_change, details.volume);
            println!(
                "       open: ${:.4}  prev close: ${:.4}  bid: ${:.4}  ask: ${:.4}",
                details.open, details.previous_close, details.bid, details.ask
            );
        } else {
            println!("{}: no quote data", sym.bold());
        }
    }
    println!();
    Ok(())
}
