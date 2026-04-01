use std::collections::{HashMap, VecDeque};

use chrono::{DateTime, NaiveDate, Utc};

use crate::api::models::QuoteData;

/// Per-symbol state: open price + rolling history.
#[derive(Debug, Clone)]
pub struct SymbolBaseline {
    pub symbol: String,
    pub open_price: f64,
    pub captured_at: DateTime<Utc>,
    /// (timestamp, last_trade) ring buffer, pruned to 2 hours
    pub price_history: VecDeque<(DateTime<Utc>, f64)>,
    /// (timestamp, volume) ring buffer, pruned to 2 hours
    pub volume_history: VecDeque<(DateTime<Utc>, i64)>,
}

/// Per-alert runtime tracking.
#[derive(Debug, Clone, Default)]
pub struct AlertState {
    pub last_fired_at: Option<DateTime<Utc>>,
    pub fire_count: u32,
}

impl AlertState {
    /// Mark the alert as having just fired. Updates `last_fired_at` (used by
    /// the cooldown check) and increments `fire_count` (useful for logging).
    pub fn record_fire(&mut self) {
        self.last_fired_at = Some(Utc::now());
        self.fire_count += 1;
    }
}

/// Full runtime state managed by the engine.
#[derive(Debug)]
pub struct EngineState {
    /// symbol → baseline (populated at/after 9:30 ET)
    pub baselines: HashMap<String, SymbolBaseline>,
    /// alert name → state (cooldown tracking)
    pub alert_states: HashMap<String, AlertState>,
    /// symbol → latest quote (refreshed each poll cycle)
    pub latest_quotes: HashMap<String, QuoteData>,
    /// Current trading session date in ET — used for day-rollover detection
    pub session_date: NaiveDate,
}

impl EngineState {
    /// Create a fresh engine state anchored to today's ET date.
    pub fn new() -> Self {
        use chrono_tz::US::Eastern;
        let today_et = Utc::now().with_timezone(&Eastern).date_naive();
        Self {
            baselines: HashMap::new(),
            alert_states: HashMap::new(),
            latest_quotes: HashMap::new(),
            session_date: today_et,
        }
    }

    /// Returns true if a new ET trading day has started and resets day-specific state.
    pub fn detect_and_handle_day_rollover(&mut self) -> bool {
        use chrono_tz::US::Eastern;
        let today_et = Utc::now().with_timezone(&Eastern).date_naive();
        if today_et > self.session_date {
            tracing::info!(
                prev_date = %self.session_date,
                new_date = %today_et,
                "New trading day — clearing baselines and alert cooldowns."
            );
            self.session_date = today_et;
            self.baselines.clear();
            self.alert_states.clear();
            true
        } else {
            false
        }
    }

    /// Collect all unique symbols referenced by non-disabled alerts.
    pub fn required_symbols_from_config(
        alerts: &[crate::config::AlertConfig],
    ) -> Vec<String> {
        let mut seen = std::collections::HashSet::new();
        alerts
            .iter()
            .filter(|a| a.enabled)
            .flat_map(|a| a.symbols.iter().cloned())
            .filter(|s| seen.insert(s.clone()))
            .collect()
    }
}
