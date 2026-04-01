use chrono::Utc;

use crate::api::models::QuoteData;
use crate::engine::state::{EngineState, SymbolBaseline};

/// Window after market open during which we capture the baseline open price.
const BASELINE_WINDOW_MINUTES: i64 = 5;

pub fn try_capture_and_update(state: &mut EngineState, quotes: &[QuoteData]) {
    use chrono::NaiveTime;
    use chrono_tz::US::Eastern;

    let now_et = Utc::now().with_timezone(&Eastern);
    let now_time = now_et.time();
    let market_open = NaiveTime::from_hms_opt(9, 30, 0).unwrap();
    let baseline_end = market_open
        + chrono::Duration::minutes(BASELINE_WINDOW_MINUTES);
    let in_open_window = now_time >= market_open && now_time < baseline_end;

    for quote in quotes {
        let sym = &quote.product.symbol;

        // Capture baseline if not yet recorded
        if !state.baselines.contains_key(sym) {
            if let Some(details) = &quote.all {
                // Prefer the API's `open` field when we're in the opening window
                // and it's non-zero. Otherwise fall back to last_trade (mid-day start).
                let open_price = if in_open_window && details.open > 0.0 {
                    details.open
                } else if details.open > 0.0 {
                    // Engine started after open — use API open field which reflects
                    // the day's official open price.
                    tracing::warn!(
                        symbol = %sym,
                        open = details.open,
                        "Engine started after market open. Using API open field as baseline."
                    );
                    details.open
                } else {
                    tracing::warn!(
                        symbol = %sym,
                        last_trade = details.last_trade,
                        "API open is zero for {}. Using last_trade as baseline.", sym
                    );
                    details.last_trade
                };

                if open_price > 0.0 {
                    tracing::info!(
                        symbol = %sym,
                        open_price = open_price,
                        "Captured baseline open price for {}", sym
                    );
                    state.baselines.insert(
                        sym.clone(),
                        SymbolBaseline {
                            symbol: sym.clone(),
                            open_price,
                            captured_at: Utc::now(),
                            price_history: std::collections::VecDeque::new(),
                            volume_history: std::collections::VecDeque::new(),
                        },
                    );
                }
            }
        }

        // Update rolling history for all symbols with a baseline
        if let Some(baseline) = state.baselines.get_mut(sym) {
            if let Some(details) = &quote.all {
                let now = Utc::now();
                baseline.price_history.push_back((now, details.last_trade));
                baseline.volume_history.push_back((now, details.volume));

                // Prune history older than 2 hours
                let cutoff = now - chrono::Duration::hours(2);
                while baseline
                    .price_history
                    .front()
                    .map(|(t, _)| *t < cutoff)
                    .unwrap_or(false)
                {
                    baseline.price_history.pop_front();
                }
                while baseline
                    .volume_history
                    .front()
                    .map(|(t, _)| *t < cutoff)
                    .unwrap_or(false)
                {
                    baseline.volume_history.pop_front();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::models::{AllQuoteDetails, Product, QuoteData};
    use crate::engine::state::EngineState;

    fn make_quote(symbol: &str, last_trade: f64, open: f64, volume: i64) -> QuoteData {
        QuoteData {
            all: Some(AllQuoteDetails {
                last_trade,
                open,
                volume,
                ..Default::default()
            }),
            intraday: None,
            product: Product {
                symbol: symbol.to_string(),
                security_type: None,
                exchange: None,
                description: None,
            },
            date_time: None,
            date_time_utc: None,
        }
    }

    #[test]
    fn captures_baseline_on_first_quote() {
        let mut state = EngineState::new();
        let quotes = vec![make_quote("BMNR", 2.50, 2.40, 100_000)];
        try_capture_and_update(&mut state, &quotes);
        let baseline = state.baselines.get("BMNR").unwrap();
        // Should use open field (2.40) when it's > 0
        assert_eq!(baseline.open_price, 2.40);
        assert_eq!(baseline.price_history.len(), 1);
    }

    #[test]
    fn does_not_recapture_existing_baseline() {
        let mut state = EngineState::new();
        let q1 = vec![make_quote("BMNR", 2.50, 2.40, 100_000)];
        try_capture_and_update(&mut state, &q1);

        let q2 = vec![make_quote("BMNR", 2.60, 2.40, 110_000)];
        try_capture_and_update(&mut state, &q2);

        let baseline = state.baselines.get("BMNR").unwrap();
        // open_price must not change on subsequent calls
        assert_eq!(baseline.open_price, 2.40);
        // History should have 2 entries
        assert_eq!(baseline.price_history.len(), 2);
    }

    #[test]
    fn falls_back_to_last_trade_when_open_is_zero() {
        // E*TRADE sometimes returns open=0.0 pre-market or for certain symbols.
        // We must fall back to last_trade rather than storing 0.0 as the baseline.
        let mut state = EngineState::new();
        let quotes = vec![make_quote("BMNR", 2.50, 0.0, 100_000)]; // open=0
        try_capture_and_update(&mut state, &quotes);

        let baseline = state.baselines.get("BMNR").unwrap();
        assert_eq!(baseline.open_price, 2.50, "must fall back to last_trade when open is zero");
    }

    #[test]
    fn old_history_entries_are_pruned() {
        // Entries older than 2 hours must be removed so the ring buffer doesn't
        // grow unbounded during a long trading session.
        let mut state = EngineState::new();

        // Establish a baseline first
        let q = vec![make_quote("BMNR", 2.40, 2.40, 100_000)];
        try_capture_and_update(&mut state, &q);

        // Manually inject an entry that is 3 hours old into the history
        let three_hours_ago = chrono::Utc::now() - chrono::Duration::hours(3);
        state
            .baselines
            .get_mut("BMNR")
            .unwrap()
            .price_history
            .push_front((three_hours_ago, 2.00)); // push to front so it's oldest

        // A new poll should prune that old entry
        let q2 = vec![make_quote("BMNR", 2.45, 2.40, 105_000)];
        try_capture_and_update(&mut state, &q2);

        let baseline = state.baselines.get("BMNR").unwrap();
        // The 3-hour-old entry should be gone; only the two recent ones remain
        assert_eq!(
            baseline.price_history.len(),
            2, // the initial capture + q2
            "entries older than 2 hours must be pruned"
        );
        assert!(
            baseline.price_history.iter().all(|(t, _)| {
                chrono::Utc::now().signed_duration_since(*t).num_hours() < 2
            }),
            "all remaining entries must be within the 2-hour window"
        );
    }
}
