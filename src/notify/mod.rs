pub mod logger;
pub mod telegram;
pub mod terminal;

use std::collections::HashMap;

use crate::config::{AlertConfig, AppConfig};
use crate::engine::evaluator::EvalResult;

pub struct Notifier {
    pub config: AppConfig,
    pub log_file: Option<String>,
}

impl Notifier {
    pub fn new(config: AppConfig, log_file: Option<String>) -> Self {
        Self { config, log_file }
    }

    pub async fn dispatch(&self, alert: &AlertConfig, result: &EvalResult) {
        let message = render_message(alert, result);

        if alert.notify.terminal {
            terminal::print_alert(alert, &message, result);
        }

        if alert.notify.log.unwrap_or(false) {
            if let Some(path) = &self.log_file {
                if let Err(e) = logger::append(path, alert, &message) {
                    tracing::warn!("Failed to write to log file: {}", e);
                }
            }
        }

        if alert.notify.telegram.unwrap_or(false) {
            if let (Some(token), Some(chat_id)) = (
                &self.config.telegram_bot_token,
                &self.config.telegram_chat_id,
            ) {
                if let Err(e) = telegram::send(token, chat_id, &message).await {
                    tracing::warn!("Telegram notification failed: {}", e);
                }
            } else {
                tracing::warn!(
                    "Telegram notify enabled for alert '{}' but TELEGRAM_BOT_TOKEN \
                     or TELEGRAM_CHAT_ID is not set.",
                    alert.name
                );
            }
        }
    }
}

/// Render the alert message template, substituting {key} placeholders.
fn render_message(alert: &AlertConfig, result: &EvalResult) -> String {
    let template = alert
        .notify
        .message
        .clone()
        .unwrap_or_else(|| format!("ALERT: {}", alert.name));

    substitute(&template, &result.context)
}

fn substitute(template: &str, ctx: &HashMap<String, f64>) -> String {
    let mut out = template.to_string();
    for (k, v) in ctx {
        // Handle {key:.1} and {key:.2} format hints
        let tag_plain = format!("{{{}}}", k);
        let tag_1dp = format!("{{{}:.1}}", k);
        let tag_2dp = format!("{{{}:.2}}", k);
        out = out.replace(&tag_2dp, &format!("{:.2}", v));
        out = out.replace(&tag_1dp, &format!("{:.1}", v));
        out = out.replace(&tag_plain, &format!("{:.2}", v));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(pairs: &[(&str, f64)]) -> HashMap<String, f64> {
        pairs.iter().map(|(k, v)| (k.to_string(), *v)).collect()
    }

    #[test]
    fn substitutes_plain_tag() {
        let result = substitute("price is {price}", &ctx(&[("price", 3.1415)]));
        assert_eq!(result, "price is 3.14");
    }

    #[test]
    fn substitutes_one_decimal_tag() {
        let result = substitute("{change_pct:.1}%", &ctx(&[("change_pct", 10.567)]));
        assert_eq!(result, "10.6%");
    }

    #[test]
    fn substitutes_two_decimal_tag() {
        let result = substitute("${price:.2}", &ctx(&[("price", 2.5)]));
        assert_eq!(result, "$2.50");
    }

    #[test]
    fn unknown_key_passes_through_unchanged() {
        let result = substitute("hello {unknown_key}", &ctx(&[]));
        assert_eq!(result, "hello {unknown_key}");
    }

    #[test]
    fn multiple_substitutions_in_one_template() {
        let result = substitute(
            "BMNR +{change_pct:.1}% @ ${price:.2}",
            &ctx(&[("change_pct", 12.34), ("price", 2.50)]),
        );
        assert_eq!(result, "BMNR +12.3% @ $2.50");
    }

    #[test]
    fn negative_change_pct_substituted_correctly() {
        let result = substitute("{change_pct:.1}%", &ctx(&[("change_pct", -5.678)]));
        assert_eq!(result, "-5.7%");
    }

    #[test]
    fn two_decimal_spec_takes_priority_over_plain() {
        // The :.2 replacement happens before the plain {} replacement,
        // so a template with {price:.2} should not leave {price} behind.
        let result = substitute("${price:.2} or {price}", &ctx(&[("price", 3.0)]));
        // :.2 → "3.00", then plain {price} → "3.00"
        assert_eq!(result, "$3.00 or 3.00");
    }

    #[test]
    fn empty_template_returns_empty() {
        let result = substitute("", &ctx(&[("price", 1.0)]));
        assert_eq!(result, "");
    }
}
