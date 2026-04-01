use chrono::Utc;
use tokio::time::Duration;

use crate::api::ETradeClient;
use crate::config::AlertsFile;
use crate::engine::{baseline, evaluator, state::EngineState};
use crate::error::AppError;
use crate::notify::Notifier;

pub struct AlertEngine {
    pub config: AlertsFile,
    pub client: ETradeClient,
    pub state: EngineState,
    pub notifier: Notifier,
}

impl AlertEngine {
    /// Build the engine. Call [`run`] to start the polling loop.
    pub fn new(config: AlertsFile, client: ETradeClient, notifier: Notifier) -> Self {
        Self {
            config,
            client,
            state: EngineState::new(),
            notifier,
        }
    }

    /// Start the alert engine. Runs forever (Ctrl-C to stop).
    ///
    /// Each cycle:
    /// 1. Detects midnight ET rollover and clears baselines
    /// 2. Fetches quotes for all symbols referenced by enabled alerts
    /// 3. Updates baselines and rolling price/volume history
    /// 4. Evaluates every enabled alert and dispatches notifications for those
    ///    that fire and are outside their cooldown window
    pub async fn run(&mut self) -> Result<(), AppError> {
        let poll_secs = self.config.poll_interval_secs.unwrap_or(30);
        tracing::info!("Alert engine started. Poll interval: {}s", poll_secs);

        loop {
            // Detect midnight ET rollover — clears baselines and cooldowns
            if self.state.detect_and_handle_day_rollover() {
                tracing::info!("Day rollover. Access token may be expired — re-run `auth` if needed.");
            }

            // Collect all symbols from enabled alerts
            let symbols = EngineState::required_symbols_from_config(&self.config.alerts);

            if symbols.is_empty() {
                tracing::warn!("No enabled alerts with symbols found. Sleeping.");
            } else {
                match self.client.get_quotes_batch(&symbols).await {
                    Err(e) => {
                        tracing::error!("Quote fetch failed: {}. Will retry next cycle.", e);
                    }
                    Ok(quotes) => {
                        // Update latest quotes
                        for q in &quotes {
                            self.state
                                .latest_quotes
                                .insert(q.product.symbol.clone(), q.clone());
                        }

                        // Update baselines and rolling history
                        baseline::try_capture_and_update(&mut self.state, &quotes);

                        // Evaluate each enabled alert
                        let alerts: Vec<_> = self
                            .config
                            .alerts
                            .iter()
                            .filter(|a| a.enabled)
                            .cloned()
                            .collect();

                        for alert in &alerts {
                            let result = evaluator::evaluate_alert(alert, &self.state);
                            if result.should_fire && self.cooldown_allows(alert) {
                                tracing::info!(alert = %alert.name, "Alert fired!");
                                self.notifier.dispatch(alert, &result).await;
                                self.state
                                    .alert_states
                                    .entry(alert.name.clone())
                                    .or_default()
                                    .record_fire();
                            }
                        }
                    }
                }
            }

            tokio::time::sleep(Duration::from_secs(poll_secs)).await;
        }
    }

    fn cooldown_allows(&self, alert: &crate::config::AlertConfig) -> bool {
        let cooldown_mins = alert.cooldown_minutes.unwrap_or(60) as i64;
        match self.state.alert_states.get(&alert.name) {
            None => true,
            Some(s) => match s.last_fired_at {
                None => true,
                Some(last) => Utc::now().signed_duration_since(last).num_minutes() >= cooldown_mins,
            },
        }
    }
}
