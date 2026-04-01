mod auth;
mod api;
mod cmd;
mod config;
mod engine;
mod error;
mod notify;

use clap::{Parser, Subcommand};

use config::AppConfig;

#[derive(Parser)]
#[command(
    name = "stock-alerts",
    version,
    about = "Multi-condition stock alert engine via E*TRADE Market API"
)]
struct Cli {
    /// Path to the alerts config file
    #[arg(long, default_value = "alerts.toml", env = "ALERTS_CONFIG")]
    config: String,

    /// Use sandbox API (apisb.etrade.com) instead of production
    #[arg(long, env = "ETRADE_SANDBOX")]
    sandbox: bool,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Perform OAuth authorization flow (opens browser, prompts for verifier)
    Auth,
    /// Start the alert monitoring engine
    Run,
    /// Fetch and display a live quote for a symbol
    Check {
        /// Ticker symbol (e.g. BMNR, ETHU)
        symbol: String,
    },
    /// Validate alerts.toml without starting the engine
    TestConfig,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Initialize structured logging — RUST_LOG env var controls level
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    // Load .env file if present (silently ignore if missing)
    dotenvy::dotenv().ok();

    let cli = Cli::parse();

    let base_url = if cli.sandbox {
        "https://apisb.etrade.com"
    } else {
        "https://api.etrade.com"
    };

    if cli.sandbox {
        tracing::info!("Using sandbox API: {}", base_url);
    }

    let result = match cli.command {
        Commands::Auth => {
            let app_config = AppConfig::from_env()?;
            cmd::auth::run(&app_config, base_url).await
        }
        Commands::Run => {
            let app_config = AppConfig::from_env()?;
            cmd::run::run(&cli.config, &app_config, base_url).await
        }
        Commands::Check { symbol } => {
            let app_config = AppConfig::from_env()?;
            cmd::check::run(&symbol, &app_config, base_url).await
        }
        Commands::TestConfig => cmd::test_config::run(&cli.config),
    };

    if let Err(e) = result {
        eprintln!("Error: {}", e);
        std::process::exit(1);
    }

    Ok(())
}
