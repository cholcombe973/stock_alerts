use std::fs::OpenOptions;
use std::io::Write;

use crate::config::AlertConfig;
use crate::error::AppError;

pub fn append(path: &str, alert: &AlertConfig, message: &str) -> Result<(), AppError> {
    // Ensure parent directory exists
    if let Some(parent) = std::path::Path::new(path).parent() {
        std::fs::create_dir_all(parent)?;
    }

    let mut file = OpenOptions::new().create(true).append(true).open(path)?;

    let timestamp = chrono::Utc::now()
        .with_timezone(&chrono_tz::US::Eastern)
        .format("%Y-%m-%d %H:%M:%S ET");

    writeln!(file, "[{}] {} | {}", timestamp, alert.name, message)?;
    Ok(())
}
