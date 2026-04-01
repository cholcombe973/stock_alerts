use serde::Deserialize;

/// Root structure of alerts.toml
#[derive(Debug, Deserialize)]
pub struct AlertsFile {
    /// How often to poll quotes in seconds (default: 30)
    pub poll_interval_secs: Option<u64>,
    /// Path to append-only alert log (omit to disable file logging)
    pub log_file: Option<String>,
    pub alerts: Vec<AlertConfig>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct AlertConfig {
    pub name: String,
    pub enabled: bool,
    /// All symbols this alert needs — engine fetches all of these each cycle
    pub symbols: Vec<String>,
    /// How conditions are combined
    pub combinator: Combinator,
    pub conditions: Vec<Condition>,
    /// Minutes before the same alert can fire again (default: 60)
    pub cooldown_minutes: Option<u64>,
    pub notify: NotifyConfig,
}

#[derive(Debug, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Combinator {
    And,
    Or,
}

/// All times are in ET (America/New_York).
/// Condition types use serde tag = "type" so TOML looks like:
///   [[alerts.conditions]]
///   type = "percent_change_from_open"
///   symbol = "BMNR"
///   ...
#[derive(Debug, Deserialize, Clone)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Condition {
    /// % change from market-open (9:30 ET) baseline price
    PercentChangeFromOpen {
        symbol: String,
        threshold: f64,
        direction: Direction,
        time_window: Option<TimeWindow>,
    },
    /// % change over a rolling look-back window
    PercentChangeRolling {
        symbol: String,
        threshold: f64,
        direction: Direction,
        /// Look-back window in minutes
        period_minutes: u64,
        time_window: Option<TimeWindow>,
    },
    /// Current volume is N× the rolling sample average
    VolumeSpike {
        symbol: String,
        /// e.g. 2.0 means 2× average volume
        multiplier: f64,
        /// Number of recent poll samples to average
        period_samples: usize,
        time_window: Option<TimeWindow>,
    },
    /// Price crosses above an absolute level
    PriceAbove {
        symbol: String,
        price: f64,
        time_window: Option<TimeWindow>,
    },
    /// Price crosses below an absolute level
    PriceBelow {
        symbol: String,
        price: f64,
        time_window: Option<TimeWindow>,
    },
    /// Standalone time gate (useful with OR combinator)
    TimeWindow { window: TimeWindow },
}

impl Condition {
    /// Return the symbol this condition monitors, if any.
    pub fn symbol(&self) -> Option<&str> {
        match self {
            Condition::PercentChangeFromOpen { symbol, .. } => Some(symbol),
            Condition::PercentChangeRolling { symbol, .. } => Some(symbol),
            Condition::VolumeSpike { symbol, .. } => Some(symbol),
            Condition::PriceAbove { symbol, .. } => Some(symbol),
            Condition::PriceBelow { symbol, .. } => Some(symbol),
            Condition::TimeWindow { .. } => None,
        }
    }

    pub fn time_window(&self) -> Option<&TimeWindow> {
        match self {
            Condition::PercentChangeFromOpen { time_window, .. } => time_window.as_ref(),
            Condition::PercentChangeRolling { time_window, .. } => time_window.as_ref(),
            Condition::VolumeSpike { time_window, .. } => time_window.as_ref(),
            Condition::PriceAbove { time_window, .. } => time_window.as_ref(),
            Condition::PriceBelow { time_window, .. } => time_window.as_ref(),
            Condition::TimeWindow { window } => Some(window),
        }
    }
}

#[derive(Debug, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    Above,
    Below,
}

/// Time window in ET. Both fields use "HH:MM" format.
#[derive(Debug, Deserialize, Clone)]
pub struct TimeWindow {
    pub start: String,
    pub end: String,
}

#[derive(Debug, Deserialize, Clone)]
pub struct NotifyConfig {
    pub terminal: bool,
    pub telegram: Option<bool>,
    pub log: Option<bool>,
    /// Message template. Supports: {symbol}, {price}, {change_pct}, {open_price}, {volume_ratio}
    pub message: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXAMPLE_TOML: &str = r#"
poll_interval_secs = 30
log_file = "data/alerts.log"

[[alerts]]
name = "BMNR-ETHU-morning-spike"
enabled = true
symbols = ["BMNR", "ETHU"]
combinator = "and"
cooldown_minutes = 120

  [[alerts.conditions]]
  type = "percent_change_from_open"
  symbol = "BMNR"
  threshold = 10.0
  direction = "above"
  [alerts.conditions.time_window]
  start = "09:30"
  end = "10:30"

  [[alerts.conditions]]
  type = "percent_change_from_open"
  symbol = "ETHU"
  threshold = 2.0
  direction = "above"
  [alerts.conditions.time_window]
  start = "09:30"
  end = "10:30"

  [alerts.notify]
  terminal = true
  telegram = true
  log = true
  message = "BMNR +{change_pct:.1}% from open @ ${price:.2}. ETHU confirming."
"#;

    #[test]
    fn parses_example_config() {
        let file: AlertsFile = toml::from_str(EXAMPLE_TOML).unwrap();
        assert_eq!(file.poll_interval_secs, Some(30));
        assert_eq!(file.alerts.len(), 1);
        let alert = &file.alerts[0];
        assert_eq!(alert.name, "BMNR-ETHU-morning-spike");
        assert_eq!(alert.combinator, Combinator::And);
        assert_eq!(alert.conditions.len(), 2);
        assert!(alert.notify.telegram == Some(true));
    }
}
