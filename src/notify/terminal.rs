use colored::Colorize;

use crate::config::AlertConfig;
use crate::engine::evaluator::EvalResult;

pub fn print_alert(alert: &AlertConfig, message: &str, result: &EvalResult) {
    let timestamp = chrono::Utc::now()
        .with_timezone(&chrono_tz::US::Eastern)
        .format("%Y-%m-%d %H:%M:%S ET");

    println!();
    println!("{}", "━".repeat(60).yellow());
    println!(
        "{} {} {}",
        "[ALERT]".bold().red(),
        timestamp.to_string().dimmed(),
        alert.name.bold()
    );
    println!("{}", message.bold().white());
    if !result.matched_conditions.is_empty() {
        println!("{}", "Conditions:".dimmed());
        for cond in &result.matched_conditions {
            println!("  {} {}", "✓".green(), cond.dimmed());
        }
    }
    println!("{}", "━".repeat(60).yellow());
    println!();
}

pub fn print_quote(symbol: &str, price: f64, change_pct: f64, volume: i64) {
    let arrow = if change_pct >= 0.0 { "▲" } else { "▼" };
    let color_fn: fn(&str) -> colored::ColoredString = if change_pct >= 0.0 {
        |s: &str| s.green()
    } else {
        |s: &str| s.red()
    };
    println!(
        "{:>6}  ${:.4}  {} {:.2}%  vol: {}",
        symbol.bold(),
        price,
        color_fn(arrow),
        change_pct,
        volume
    );
}
