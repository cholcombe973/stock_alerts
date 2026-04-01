use std::io::{self, Write};

use crate::error::AppError;

/// Open a URL in the user's default browser.
pub fn open_browser(url: &str) -> Result<(), AppError> {
    // `open` crate would work too, but using process::Command avoids an extra dep.
    let result = std::process::Command::new("open").arg(url).status();
    match result {
        Ok(status) if status.success() => Ok(()),
        _ => {
            // If open fails (e.g. non-macOS), just print the URL and continue.
            eprintln!("Could not open browser automatically. Please visit:\n  {}", url);
            Ok(())
        }
    }
}

/// Prompt the user to paste the OAuth verifier code and return it.
pub fn prompt_for_verifier() -> Result<String, AppError> {
    print!("Enter the verifier code from E*TRADE: ");
    io::stdout().flush()?;
    let mut input = String::new();
    io::stdin().read_line(&mut input)?;
    let verifier = input.trim().to_string();
    if verifier.is_empty() {
        return Err(AppError::OAuth("Verifier code cannot be empty.".into()));
    }
    Ok(verifier)
}
