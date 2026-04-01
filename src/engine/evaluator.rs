use std::collections::HashMap;

use chrono::{NaiveTime, Utc};
use chrono_tz::US::Eastern;

use crate::config::{AlertConfig, Combinator, Condition, Direction, TimeWindow};
use crate::engine::state::EngineState;

/// Result of evaluating a single alert against current state.
#[derive(Debug)]
pub struct EvalResult {
    pub should_fire: bool,
    /// Human-readable descriptions of which conditions fired
    pub matched_conditions: Vec<String>,
    /// Numeric context for message templating: price, change_pct, open_price, volume_ratio
    pub context: HashMap<String, f64>,
}

pub fn evaluate_alert(alert: &AlertConfig, state: &EngineState) -> EvalResult {
    let results: Vec<ConditionResult> = alert
        .conditions
        .iter()
        .map(|c| evaluate_condition(c, state))
        .collect();

    let should_fire = match alert.combinator {
        Combinator::And => results.iter().all(|r| r.triggered),
        Combinator::Or => results.iter().any(|r| r.triggered),
    };

    let mut context = HashMap::new();
    let mut matched = Vec::new();
    for r in &results {
        if r.triggered {
            matched.push(r.description.clone());
            context.extend(r.context.clone());
        }
    }

    EvalResult {
        should_fire,
        matched_conditions: matched,
        context,
    }
}

struct ConditionResult {
    triggered: bool,
    description: String,
    context: HashMap<String, f64>,
}

fn evaluate_condition(cond: &Condition, state: &EngineState) -> ConditionResult {
    // Time window gate — if the condition has a time window and we're outside it,
    // the condition is false regardless of price.
    if let Some(window) = cond.time_window() {
        if !in_time_window(window) {
            return ConditionResult {
                triggered: false,
                description: "outside time window".into(),
                context: HashMap::new(),
            };
        }
    }

    match cond {
        Condition::PercentChangeFromOpen {
            symbol,
            threshold,
            direction,
            ..
        } => {
            let Some(baseline) = state.baselines.get(symbol) else {
                tracing::debug!(symbol = %symbol, "No baseline yet — cannot evaluate PercentChangeFromOpen");
                return not_ready(format!("{}: no baseline", symbol));
            };
            let current = last_trade(state, symbol);
            if current == 0.0 {
                return not_ready(format!("{}: no quote", symbol));
            }
            let pct = (current - baseline.open_price) / baseline.open_price * 100.0;
            let triggered = match direction {
                Direction::Above => pct >= *threshold,
                Direction::Below => pct <= -threshold.abs(),
            };
            let mut ctx = HashMap::new();
            ctx.insert("price".into(), current);
            ctx.insert("change_pct".into(), pct);
            ctx.insert("open_price".into(), baseline.open_price);
            ConditionResult {
                triggered,
                description: format!("{} {:.2}% from open", symbol, pct),
                context: ctx,
            }
        }

        Condition::PercentChangeRolling {
            symbol,
            threshold,
            direction,
            period_minutes,
            ..
        } => {
            let Some(baseline) = state.baselines.get(symbol) else {
                return not_ready(format!("{}: no baseline", symbol));
            };
            let cutoff = Utc::now() - chrono::Duration::minutes(*period_minutes as i64);
            let period_open = baseline
                .price_history
                .iter()
                .find(|(t, _)| *t >= cutoff)
                .map(|(_, p)| *p);
            let Some(period_open) = period_open else {
                return not_ready(format!("{}: insufficient price history", symbol));
            };
            let current = last_trade(state, symbol);
            let pct = (current - period_open) / period_open * 100.0;
            let triggered = match direction {
                Direction::Above => pct >= *threshold,
                Direction::Below => pct <= -threshold.abs(),
            };
            let mut ctx = HashMap::new();
            ctx.insert("price".into(), current);
            ctx.insert("change_pct".into(), pct);
            ConditionResult {
                triggered,
                description: format!("{} {:.2}% over {}m", symbol, pct, period_minutes),
                context: ctx,
            }
        }

        Condition::VolumeSpike {
            symbol,
            multiplier,
            period_samples,
            ..
        } => {
            let Some(baseline) = state.baselines.get(symbol) else {
                return not_ready(format!("{}: no baseline", symbol));
            };
            let samples: Vec<i64> = baseline
                .volume_history
                .iter()
                .rev()
                .take(*period_samples)
                .map(|(_, v)| *v)
                .collect();
            if samples.is_empty() {
                return not_ready(format!("{}: no volume history", symbol));
            }
            let avg = samples.iter().sum::<i64>() as f64 / samples.len() as f64;
            let current_vol = state
                .latest_quotes
                .get(symbol)
                .and_then(|q| q.all.as_ref())
                .map(|a| a.volume)
                .unwrap_or(0);
            let ratio = if avg > 0.0 {
                current_vol as f64 / avg
            } else {
                0.0
            };
            let triggered = ratio >= *multiplier;
            let mut ctx = HashMap::new();
            ctx.insert("volume_ratio".into(), ratio);
            ConditionResult {
                triggered,
                description: format!("{} volume {:.1}× avg", symbol, ratio),
                context: ctx,
            }
        }

        Condition::PriceAbove { symbol, price, .. } => {
            let current = last_trade(state, symbol);
            let triggered = current >= *price;
            let mut ctx = HashMap::new();
            ctx.insert("price".into(), current);
            ConditionResult {
                triggered,
                description: format!("{} @ {:.2} (above {:.2})", symbol, current, price),
                context: ctx,
            }
        }

        Condition::PriceBelow { symbol, price, .. } => {
            let current = last_trade(state, symbol);
            let triggered = current <= *price;
            let mut ctx = HashMap::new();
            ctx.insert("price".into(), current);
            ConditionResult {
                triggered,
                description: format!("{} @ {:.2} (below {:.2})", symbol, current, price),
                context: ctx,
            }
        }

        Condition::TimeWindow { window } => ConditionResult {
            triggered: in_time_window(window),
            description: format!("time window {}-{}", window.start, window.end),
            context: HashMap::new(),
        },
    }
}

fn last_trade(state: &EngineState, symbol: &str) -> f64 {
    state
        .latest_quotes
        .get(symbol)
        .and_then(|q| q.all.as_ref())
        .map(|a| a.last_trade)
        .unwrap_or(0.0)
}

fn not_ready(description: String) -> ConditionResult {
    ConditionResult {
        triggered: false,
        description,
        context: HashMap::new(),
    }
}

fn in_time_window(window: &TimeWindow) -> bool {
    let now_et = Utc::now().with_timezone(&Eastern);
    let now_time = now_et.time();
    let Ok(start) = NaiveTime::parse_from_str(&window.start, "%H:%M") else {
        return false;
    };
    let Ok(end) = NaiveTime::parse_from_str(&window.end, "%H:%M") else {
        return false;
    };
    now_time >= start && now_time < end
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use super::*;
    use crate::api::models::{AllQuoteDetails, Product, QuoteData};
    use crate::config::{AlertConfig, Combinator, NotifyConfig};
    use crate::engine::state::{EngineState, SymbolBaseline};

    fn make_state_with_baseline(symbol: &str, open: f64, current: f64, volume: i64) -> EngineState {
        let mut state = EngineState::new();
        let baseline = SymbolBaseline {
            symbol: symbol.to_string(),
            open_price: open,
            captured_at: Utc::now(),
            price_history: VecDeque::new(),
            volume_history: VecDeque::new(),
        };
        state.baselines.insert(symbol.to_string(), baseline);
        state.latest_quotes.insert(
            symbol.to_string(),
            QuoteData {
                all: Some(AllQuoteDetails {
                    last_trade: current,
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
            },
        );
        state
    }

    fn simple_alert(combinator: Combinator, conditions: Vec<Condition>) -> AlertConfig {
        AlertConfig {
            name: "test".into(),
            enabled: true,
            symbols: vec!["BMNR".into()],
            combinator,
            conditions,
            cooldown_minutes: None,
            notify: NotifyConfig {
                terminal: true,
                telegram: None,
                log: None,
                message: None,
            },
        }
    }

    #[test]
    fn percent_change_from_open_fires_at_threshold() {
        // open=2.00, current=2.22 → +11% — threshold 10% should fire
        let state = make_state_with_baseline("BMNR", 2.00, 2.22, 100_000);
        let alert = simple_alert(
            Combinator::And,
            vec![Condition::PercentChangeFromOpen {
                symbol: "BMNR".into(),
                threshold: 10.0,
                direction: Direction::Above,
                time_window: None, // no time gate in unit test
            }],
        );
        let result = evaluate_alert(&alert, &state);
        assert!(result.should_fire, "should fire at +11%");
        assert!(result.context.contains_key("change_pct"));
    }

    #[test]
    fn percent_change_from_open_does_not_fire_below_threshold() {
        // open=2.00, current=2.05 → +2.5% — below 10% threshold
        let state = make_state_with_baseline("BMNR", 2.00, 2.05, 100_000);
        let alert = simple_alert(
            Combinator::And,
            vec![Condition::PercentChangeFromOpen {
                symbol: "BMNR".into(),
                threshold: 10.0,
                direction: Direction::Above,
                time_window: None,
            }],
        );
        let result = evaluate_alert(&alert, &state);
        assert!(!result.should_fire);
    }

    #[test]
    fn and_combinator_requires_all_conditions() {
        let mut state = make_state_with_baseline("BMNR", 2.00, 2.25, 100_000); // +12.5%
        // ETHU: open=10.00, current=10.05 → +0.5% — below 2% threshold
        let ethu_baseline = SymbolBaseline {
            symbol: "ETHU".into(),
            open_price: 10.00,
            captured_at: Utc::now(),
            price_history: VecDeque::new(),
            volume_history: VecDeque::new(),
        };
        state.baselines.insert("ETHU".into(), ethu_baseline);
        state.latest_quotes.insert(
            "ETHU".into(),
            QuoteData {
                all: Some(AllQuoteDetails {
                    last_trade: 10.05,
                    ..Default::default()
                }),
                intraday: None,
                product: Product {
                    symbol: "ETHU".into(),
                    security_type: None,
                    exchange: None,
                    description: None,
                },
                date_time: None,
                date_time_utc: None,
            },
        );

        let alert = simple_alert(
            Combinator::And,
            vec![
                Condition::PercentChangeFromOpen {
                    symbol: "BMNR".into(),
                    threshold: 10.0,
                    direction: Direction::Above,
                    time_window: None,
                },
                Condition::PercentChangeFromOpen {
                    symbol: "ETHU".into(),
                    threshold: 2.0,
                    direction: Direction::Above,
                    time_window: None,
                },
            ],
        );
        let result = evaluate_alert(&alert, &state);
        // BMNR fired but ETHU did not — AND should be false
        assert!(!result.should_fire, "AND requires both conditions true");
    }

    #[test]
    fn or_combinator_fires_on_any() {
        let state = make_state_with_baseline("BMNR", 2.00, 2.25, 100_000); // +12.5%
        let alert = simple_alert(
            Combinator::Or,
            vec![
                Condition::PercentChangeFromOpen {
                    symbol: "BMNR".into(),
                    threshold: 10.0,
                    direction: Direction::Above,
                    time_window: None,
                },
                Condition::PriceAbove {
                    symbol: "BMNR".into(),
                    price: 999.0, // won't fire
                    time_window: None,
                },
            ],
        );
        let result = evaluate_alert(&alert, &state);
        assert!(result.should_fire, "OR fires when at least one condition is true");
    }

    // ── Direction::Below ──────────────────────────────────────────────────────

    #[test]
    fn percent_change_from_open_fires_when_down_past_threshold() {
        // open=2.00, current=1.78 → -11% — below -10% threshold
        let state = make_state_with_baseline("BMNR", 2.00, 1.78, 50_000);
        let alert = simple_alert(
            Combinator::And,
            vec![Condition::PercentChangeFromOpen {
                symbol: "BMNR".into(),
                threshold: 10.0,
                direction: Direction::Below,
                time_window: None,
            }],
        );
        let result = evaluate_alert(&alert, &state);
        assert!(result.should_fire, "should fire at -11%");
        let pct = result.context["change_pct"];
        assert!(pct < -10.0, "change_pct should be negative");
    }

    #[test]
    fn percent_change_from_open_does_not_fire_small_drop() {
        // open=2.00, current=1.95 → -2.5% — above -10% threshold, should not fire
        let state = make_state_with_baseline("BMNR", 2.00, 1.95, 50_000);
        let alert = simple_alert(
            Combinator::And,
            vec![Condition::PercentChangeFromOpen {
                symbol: "BMNR".into(),
                threshold: 10.0,
                direction: Direction::Below,
                time_window: None,
            }],
        );
        let result = evaluate_alert(&alert, &state);
        assert!(!result.should_fire);
    }

    // ── No baseline / no quote ────────────────────────────────────────────────

    #[test]
    fn no_baseline_returns_false_without_panic() {
        let state = EngineState::new(); // empty — no baselines, no quotes
        let alert = simple_alert(
            Combinator::And,
            vec![Condition::PercentChangeFromOpen {
                symbol: "BMNR".into(),
                threshold: 10.0,
                direction: Direction::Above,
                time_window: None,
            }],
        );
        let result = evaluate_alert(&alert, &state);
        assert!(!result.should_fire, "missing baseline must not panic and must return false");
    }

    #[test]
    fn no_quote_for_price_above_returns_false() {
        // PriceAbove with no quote in latest_quotes → last_trade returns 0.0 → never >= threshold
        let state = EngineState::new();
        let alert = simple_alert(
            Combinator::And,
            vec![Condition::PriceAbove {
                symbol: "BMNR".into(),
                price: 0.01,
                time_window: None,
            }],
        );
        let result = evaluate_alert(&alert, &state);
        assert!(!result.should_fire, "0.0 last_trade must not match price > 0");
    }

    // ── PriceAbove / PriceBelow boundary ──────────────────────────────────────

    #[test]
    fn price_above_fires_at_exact_threshold() {
        let state = make_state_with_baseline("BMNR", 2.00, 5.00, 100_000);
        let alert = simple_alert(
            Combinator::And,
            vec![Condition::PriceAbove {
                symbol: "BMNR".into(),
                price: 5.00, // exact match
                time_window: None,
            }],
        );
        let result = evaluate_alert(&alert, &state);
        assert!(result.should_fire, "price == threshold must fire for PriceAbove (>=)");
    }

    #[test]
    fn price_below_fires_at_exact_threshold() {
        let state = make_state_with_baseline("BMNR", 2.00, 5.00, 100_000);
        let alert = simple_alert(
            Combinator::And,
            vec![Condition::PriceBelow {
                symbol: "BMNR".into(),
                price: 5.00, // exact match
                time_window: None,
            }],
        );
        let result = evaluate_alert(&alert, &state);
        assert!(result.should_fire, "price == threshold must fire for PriceBelow (<=)");
    }

    #[test]
    fn price_above_does_not_fire_when_one_cent_below() {
        let state = make_state_with_baseline("BMNR", 2.00, 4.99, 100_000);
        let alert = simple_alert(
            Combinator::And,
            vec![Condition::PriceAbove {
                symbol: "BMNR".into(),
                price: 5.00,
                time_window: None,
            }],
        );
        let result = evaluate_alert(&alert, &state);
        assert!(!result.should_fire);
    }

    // ── PercentChangeRolling ──────────────────────────────────────────────────

    #[test]
    fn percent_change_rolling_fires_with_sufficient_history() {
        let mut state = make_state_with_baseline("BMNR", 2.00, 2.20, 100_000);
        // Inject a price history entry from 10 minutes ago at 2.00
        let ten_min_ago = Utc::now() - chrono::Duration::minutes(10);
        state
            .baselines
            .get_mut("BMNR")
            .unwrap()
            .price_history
            .push_back((ten_min_ago, 2.00));

        let alert = simple_alert(
            Combinator::And,
            vec![Condition::PercentChangeRolling {
                symbol: "BMNR".into(),
                threshold: 5.0,  // 2.00 → 2.20 = +10%, above 5%
                direction: Direction::Above,
                period_minutes: 15,
                time_window: None,
            }],
        );
        let result = evaluate_alert(&alert, &state);
        assert!(result.should_fire, "10% rolling move should fire 5% threshold");
        assert!(result.context.contains_key("change_pct"));
    }

    #[test]
    fn percent_change_rolling_returns_not_ready_with_no_history() {
        let state = make_state_with_baseline("BMNR", 2.00, 2.20, 100_000);
        // No price_history entries — the rolling look-back finds nothing
        let alert = simple_alert(
            Combinator::And,
            vec![Condition::PercentChangeRolling {
                symbol: "BMNR".into(),
                threshold: 5.0,
                direction: Direction::Above,
                period_minutes: 15,
                time_window: None,
            }],
        );
        let result = evaluate_alert(&alert, &state);
        assert!(!result.should_fire, "no history → not ready → must not fire");
    }

    #[test]
    fn percent_change_rolling_ignores_history_outside_window() {
        let mut state = make_state_with_baseline("BMNR", 2.00, 2.20, 100_000);
        // Only inject a price from 20 minutes ago — outside the 15-minute window
        let old = Utc::now() - chrono::Duration::minutes(20);
        state
            .baselines
            .get_mut("BMNR")
            .unwrap()
            .price_history
            .push_back((old, 1.00));

        let alert = simple_alert(
            Combinator::And,
            vec![Condition::PercentChangeRolling {
                symbol: "BMNR".into(),
                threshold: 5.0,
                direction: Direction::Above,
                period_minutes: 15,
                time_window: None,
            }],
        );
        let result = evaluate_alert(&alert, &state);
        assert!(!result.should_fire, "history outside the window must not count");
    }

    // ── VolumeSpike ───────────────────────────────────────────────────────────

    #[test]
    fn volume_spike_fires_when_current_exceeds_multiplier() {
        let mut state = make_state_with_baseline("BMNR", 2.00, 2.05, 300_000);
        // Populate volume history with 10 samples of 100k
        let baseline = state.baselines.get_mut("BMNR").unwrap();
        for i in 0..10 {
            let t = Utc::now() - chrono::Duration::minutes(i);
            baseline.volume_history.push_back((t, 100_000));
        }
        // Current volume is 300k (set in make_state_with_baseline) → 3× avg

        let alert = simple_alert(
            Combinator::And,
            vec![Condition::VolumeSpike {
                symbol: "BMNR".into(),
                multiplier: 2.5,
                period_samples: 10,
                time_window: None,
            }],
        );
        let result = evaluate_alert(&alert, &state);
        assert!(result.should_fire, "300k volume vs 100k avg = 3× — should fire at 2.5× threshold");
        assert!(result.context.contains_key("volume_ratio"));
        let ratio = result.context["volume_ratio"];
        assert!((ratio - 3.0).abs() < 0.01, "ratio should be ~3.0, got {}", ratio);
    }

    #[test]
    fn volume_spike_does_not_fire_below_multiplier() {
        let mut state = make_state_with_baseline("BMNR", 2.00, 2.05, 150_000);
        let baseline = state.baselines.get_mut("BMNR").unwrap();
        for i in 0..5 {
            let t = Utc::now() - chrono::Duration::minutes(i);
            baseline.volume_history.push_back((t, 100_000));
        }
        // 150k / 100k = 1.5× — below 3× threshold

        let alert = simple_alert(
            Combinator::And,
            vec![Condition::VolumeSpike {
                symbol: "BMNR".into(),
                multiplier: 3.0,
                period_samples: 5,
                time_window: None,
            }],
        );
        let result = evaluate_alert(&alert, &state);
        assert!(!result.should_fire);
    }

    #[test]
    fn volume_spike_returns_not_ready_with_no_history() {
        let state = make_state_with_baseline("BMNR", 2.00, 2.05, 300_000);
        // No volume_history entries
        let alert = simple_alert(
            Combinator::And,
            vec![Condition::VolumeSpike {
                symbol: "BMNR".into(),
                multiplier: 2.0,
                period_samples: 10,
                time_window: None,
            }],
        );
        let result = evaluate_alert(&alert, &state);
        assert!(!result.should_fire, "no volume history → not ready → must not fire");
    }

    // ── Context fields populated correctly ────────────────────────────────────

    #[test]
    fn eval_result_context_has_price_and_change_pct() {
        // open=2.00, current=2.24 → +12%
        let state = make_state_with_baseline("BMNR", 2.00, 2.24, 100_000);
        let alert = simple_alert(
            Combinator::And,
            vec![Condition::PercentChangeFromOpen {
                symbol: "BMNR".into(),
                threshold: 10.0,
                direction: Direction::Above,
                time_window: None,
            }],
        );
        let result = evaluate_alert(&alert, &state);
        assert!(result.should_fire);
        assert_eq!(result.context["price"], 2.24);
        assert_eq!(result.context["open_price"], 2.00);
        let pct = result.context["change_pct"];
        assert!((pct - 12.0).abs() < 0.01, "expected ~12%, got {}", pct);
    }

    // ── Exact threshold boundary ──────────────────────────────────────────────

    #[test]
    fn percent_change_from_open_fires_at_exact_threshold() {
        // open=2.00, current=2.20 → exactly +10.0% — threshold is >= so must fire
        let state = make_state_with_baseline("BMNR", 2.00, 2.20, 100_000);
        let alert = simple_alert(
            Combinator::And,
            vec![Condition::PercentChangeFromOpen {
                symbol: "BMNR".into(),
                threshold: 10.0,
                direction: Direction::Above,
                time_window: None,
            }],
        );
        let result = evaluate_alert(&alert, &state);
        assert!(result.should_fire, "exactly +10% must fire a 10% threshold (>=)");
    }

    #[test]
    fn percent_change_from_open_does_not_fire_just_under_threshold() {
        // open=2.00, current=2.1999 → just under +10% — must not fire
        let state = make_state_with_baseline("BMNR", 2.00, 2.1999, 100_000);
        let alert = simple_alert(
            Combinator::And,
            vec![Condition::PercentChangeFromOpen {
                symbol: "BMNR".into(),
                threshold: 10.0,
                direction: Direction::Above,
                time_window: None,
            }],
        );
        let result = evaluate_alert(&alert, &state);
        assert!(!result.should_fire, "just under 10% must not fire");
    }

    // ── VolumeSpike zero-average guard ────────────────────────────────────────

    #[test]
    fn volume_spike_does_not_panic_when_average_is_zero() {
        // If all volume history samples are 0, avg=0. Division by zero must not panic.
        let mut state = make_state_with_baseline("BMNR", 2.00, 2.05, 500_000);
        let baseline = state.baselines.get_mut("BMNR").unwrap();
        for i in 0..5 {
            let t = Utc::now() - chrono::Duration::minutes(i);
            baseline.volume_history.push_back((t, 0)); // all zeros
        }
        let alert = simple_alert(
            Combinator::And,
            vec![Condition::VolumeSpike {
                symbol: "BMNR".into(),
                multiplier: 2.0,
                period_samples: 5,
                time_window: None,
            }],
        );
        let result = evaluate_alert(&alert, &state);
        // avg=0 → ratio=0.0 → does not fire (and does not panic)
        assert!(!result.should_fire);
    }

    // ── Cooldown logic ────────────────────────────────────────────────────────
    // cooldown_allows() lives in runner.rs but the AlertState it operates on
    // is in state.rs. Test the state tracking directly.

    #[test]
    fn alert_state_records_fire_and_increments_count() {
        use crate::engine::state::AlertState;
        let mut s = AlertState::default();
        assert!(s.last_fired_at.is_none());
        assert_eq!(s.fire_count, 0);

        s.record_fire();
        assert!(s.last_fired_at.is_some());
        assert_eq!(s.fire_count, 1);

        s.record_fire();
        assert_eq!(s.fire_count, 2);
    }

    // ── required_symbols_from_config ─────────────────────────────────────────

    #[test]
    fn required_symbols_deduplicates_across_alerts() {
        use crate::config::NotifyConfig;

        let make = |name: &str, syms: Vec<&str>| AlertConfig {
            name: name.into(),
            enabled: true,
            symbols: syms.into_iter().map(String::from).collect(),
            combinator: Combinator::And,
            conditions: vec![],
            cooldown_minutes: None,
            notify: NotifyConfig {
                terminal: true,
                telegram: None,
                log: None,
                message: None,
            },
        };

        let alerts = vec![
            make("a1", vec!["BMNR", "ETHU"]),
            make("a2", vec!["BMNR", "SPY"]),
        ];
        let mut symbols = EngineState::required_symbols_from_config(&alerts);
        symbols.sort();
        assert_eq!(symbols, vec!["BMNR", "ETHU", "SPY"], "BMNR must appear only once");
    }

    #[test]
    fn required_symbols_excludes_disabled_alerts() {
        use crate::config::NotifyConfig;

        let alerts = vec![AlertConfig {
            name: "disabled".into(),
            enabled: false,
            symbols: vec!["SECRET".into()],
            combinator: Combinator::And,
            conditions: vec![],
            cooldown_minutes: None,
            notify: NotifyConfig {
                terminal: false,
                telegram: None,
                log: None,
                message: None,
            },
        }];
        let symbols = EngineState::required_symbols_from_config(&alerts);
        assert!(symbols.is_empty(), "disabled alert symbols must not be fetched");
    }
}
