use colored::Colorize;

use crate::config::AlertsFile;
use crate::error::AppError;

pub fn run(config_path: &str) -> Result<(), AppError> {
    let content = std::fs::read_to_string(config_path)
        .map_err(|e| AppError::Config(format!("Cannot read {}: {}", config_path, e)))?;

    let file: AlertsFile = toml::from_str(&content)
        .map_err(|e| AppError::Config(format!("Parse error in {}: {}", config_path, e)))?;

    println!("{} {}", "✓".green().bold(), config_path.bold());
    println!(
        "  poll_interval_secs : {}",
        file.poll_interval_secs.unwrap_or(30)
    );
    println!(
        "  log_file           : {}",
        file.log_file.as_deref().unwrap_or("(disabled)")
    );
    println!("  alerts             : {}", file.alerts.len());

    for alert in &file.alerts {
        let status = if alert.enabled {
            "enabled".green()
        } else {
            "disabled".dimmed()
        };
        println!(
            "\n  {} [{}] ({} condition(s), combinator={})",
            alert.name.bold(),
            status,
            alert.conditions.len(),
            format!("{:?}", alert.combinator).to_lowercase()
        );
        println!(
            "    symbols  : {}",
            alert.symbols.join(", ")
        );
        println!(
            "    cooldown : {}m",
            alert.cooldown_minutes.unwrap_or(60)
        );
        println!(
            "    notify   : terminal={}, telegram={}, log={}",
            alert.notify.terminal,
            alert.notify.telegram.unwrap_or(false),
            alert.notify.log.unwrap_or(false)
        );
        for (i, cond) in alert.conditions.iter().enumerate() {
            println!("    condition[{}]: {:?}", i, cond);
        }
    }

    println!();
    Ok(())
}
