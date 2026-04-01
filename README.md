# stock-alerts

A Rust CLI that polls the E\*TRADE Market API and fires multi-condition alerts that Power E\*TRADE can't handle natively — sent to your terminal, a log file, and your phone via Telegram.

**Example:** alert me when BMNR is up more than 10% in the first hour of the session *and* ETHU (ETH proxy ETF) is also moving up, confirming the move isn't isolated.

---

## Features

- **Complex conditions** — percentage change from open, rolling momentum, volume spikes, absolute price levels
- **Time windows** — conditions only active during market hours you specify (ET)
- **AND / OR combinators** — combine any conditions with any logic
- **Cooldowns** — suppress repeat alerts for a configurable window after firing
- **Phone notifications** — Telegram bot (free, instant)
- **Sandbox mode** — test against E\*TRADE's sandbox API before going live

---

## Requirements

- Rust 1.80+
- An [E\*TRADE developer account](https://developer.etrade.com) with API keys
- A Telegram bot token (see setup below)

---

## Installation

```bash
git clone <repo>
cd stock-alerts
cargo build --release
# Binary is at target/release/stock-alerts
```

---

## Setup

### 1. E\*TRADE API credentials

Apply for API access at [developer.etrade.com](https://developer.etrade.com). You'll receive a **consumer key** and **consumer secret**.

```bash
cp .env.example .env
```

Edit `.env`:

```env
ETRADE_CONSUMER_KEY=your_consumer_key
ETRADE_CONSUMER_SECRET=your_consumer_secret
```

### 2. Telegram bot (for phone alerts)

1. Open Telegram and message **@BotFather** → `/newbot`
2. Copy the bot token BotFather gives you
3. Start a chat with your new bot (send it any message)
4. Get your chat ID by visiting:
   ```
   https://api.telegram.org/bot<YOUR_TOKEN>/getUpdates
   ```
   Look for `"chat":{"id":XXXXXXXXX}` in the response.

Add to `.env`:

```env
TELEGRAM_BOT_TOKEN=123456789:ABCdef...
TELEGRAM_CHAT_ID=123456789
```

> **Never paste your bot token into any chat, including this one.** If you accidentally expose it, revoke it immediately via BotFather (`/mybots` → API Token → Revoke).

### 3. Configure your alerts

Edit `alerts.toml`. See [Alert Configuration](#alert-configuration) below.

---

## Usage

### Authorize (required once per trading day)

E\*TRADE access tokens expire at **midnight ET** each night. Run this each morning before the market opens:

```bash
cargo run -- auth
# Opens your browser to E*TRADE's login page.
# Paste the verifier code shown after you authorize.
# Token saved to data/etrade_tokens.json
```

For sandbox testing:

```bash
cargo run -- --sandbox auth
```

### Start monitoring

```bash
cargo run -- run
```

```bash
cargo run -- --sandbox run        # sandbox mode
RUST_LOG=debug cargo run -- run   # verbose logging
```

### Check a live quote

```bash
cargo run -- check BMNR
cargo run -- check ETHU
```

### Validate your config without running

```bash
cargo run -- test-config
cargo run -- test-config --config my-other-alerts.toml
```

---

## Alert Configuration

All alerts are defined in `alerts.toml`. Run `test-config` after any change to catch syntax errors.

### Top-level settings

```toml
poll_interval_secs = 30       # how often to fetch quotes (minimum ~15s practical)
log_file = "data/alerts.log"  # append-only log; remove key to disable
```

### Alert structure

```toml
[[alerts]]
name = "my-alert"             # unique name used in logs and Telegram messages
enabled = true                # set false to temporarily disable without deleting
symbols = ["BMNR", "ETHU"]   # all symbols this alert needs quotes for
combinator = "and"            # "and" = all conditions must be true, "or" = any
cooldown_minutes = 120        # minimum minutes between repeat firings (default: 60)

  [[alerts.conditions]]
  # ... one or more conditions (see below)

  [alerts.notify]
  terminal = true             # always print to terminal
  telegram = true             # send Telegram message (requires .env tokens)
  log = true                  # append to log_file
  message = "BMNR +{change_pct:.1}% from open @ ${price:.2}"
```

### Condition types

All conditions support an optional `[alerts.conditions.time_window]` block with `start` and `end` in `"HH:MM"` format (ET timezone). Outside the window the condition evaluates to false.

---

#### `percent_change_from_open`

Fires when price moves a given percentage from the market-open baseline (9:30 ET).

```toml
[[alerts.conditions]]
type = "percent_change_from_open"
symbol = "BMNR"
threshold = 10.0       # percent
direction = "above"    # "above" = up, "below" = down
[alerts.conditions.time_window]
start = "09:30"
end = "10:30"          # first hour only
```

---

#### `percent_change_rolling`

Fires when price moves a given percentage over the last N minutes (rolling look-back).

```toml
[[alerts.conditions]]
type = "percent_change_rolling"
symbol = "BMNR"
threshold = 5.0
direction = "above"
period_minutes = 15     # look back 15 minutes from now
```

---

#### `volume_spike`

Fires when current volume is N× the recent average. Useful for detecting unusual activity before price moves.

```toml
[[alerts.conditions]]
type = "volume_spike"
symbol = "BMNR"
multiplier = 3.0        # current volume must be 3× the rolling average
period_samples = 10     # average over the last 10 poll samples (~5 min at 30s interval)
```

---

#### `price_above` / `price_below`

Fires when price crosses an absolute level.

```toml
[[alerts.conditions]]
type = "price_above"
symbol = "BMNR"
price = 5.00
```

---

### Message templates

The `message` field supports `{key}` placeholders populated from the fired conditions:

| Placeholder | Description |
|---|---|
| `{price}` | Current last-trade price (2 decimal places) |
| `{price:.2}` | Same, explicit 2dp |
| `{change_pct:.1}` | Percent change, 1 decimal place |
| `{open_price}` | Baseline open price |
| `{volume_ratio:.1}` | Volume ratio for `volume_spike` conditions |

Unknown placeholders pass through unchanged.

---

### Example: the BMNR + ETH correlation alert

```toml
[[alerts]]
name = "BMNR-ETHU-correlated-morning-spike"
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
  message = "BMNR +{change_pct:.1}% from open @ ${price:.4}. ETHU confirming ETH move."
```

---

## Daily workflow

E\*TRADE tokens expire at midnight ET, so each trading day:

```bash
cargo run -- auth       # ~30 seconds, opens browser
cargo run -- run        # leave running during market hours
```

The engine handles day rollovers automatically (clears open-price baselines at midnight ET), but a fresh auth is required each day.

---

## Project structure

```
src/
  main.rs              # CLI entry point (clap subcommands)
  error.rs             # AppError enum
  config/
    alert_config.rs    # AlertsFile, AlertConfig, Condition types (TOML schema)
    app_config.rs      # AppConfig loaded from .env
  auth/
    oauth.rs           # OAuth 1.0a HMAC-SHA1 signer
    token_store.rs     # Persist/load access token (data/etrade_tokens.json, 0600)
    verifier.rs        # Open browser + prompt for verifier code
  api/
    client.rs          # Signed HTTP client wrapping reqwest
    models.rs          # E*TRADE quote response types
    quote.rs           # get_quotes() / get_quotes_batch()
  engine/
    baseline.rs        # Capture 9:30 ET open price, maintain rolling history
    evaluator.rs       # Evaluate alert conditions against current state
    runner.rs          # Main async poll loop
    state.rs           # EngineState, SymbolBaseline, AlertState
  notify/
    terminal.rs        # Colored terminal output
    telegram.rs        # Telegram Bot API
    logger.rs          # Append-only log file
  cmd/
    auth.rs            # `auth` subcommand
    run.rs             # `run` subcommand
    check.rs           # `check <SYMBOL>` subcommand
    test_config.rs     # `test-config` subcommand
```

---

## Troubleshooting

**`Error: No access token. Run stock-alerts auth first.`**
Run `cargo run -- auth`. Tokens expire at midnight ET — you need to re-auth each trading day.

**`Error: Access token expired.`**
Same — run `auth` again.

**Telegram messages not arriving**
- Check `TELEGRAM_BOT_TOKEN` and `TELEGRAM_CHAT_ID` are set in `.env`
- Make sure you started a conversation with your bot (send it `/start`)
- Confirm `telegram = true` in the alert's `[alerts.notify]` block
- Run with `RUST_LOG=warn` to see Telegram error details

**Quotes return no data for a symbol**
Run `cargo run -- check <SYMBOL>` to test the symbol directly. Some symbols may not be available in sandbox mode.

**Alert never fires**
- Run `cargo run -- test-config` to validate the config
- Check the time window — conditions outside `[start, end)` always evaluate false
- Use `RUST_LOG=debug cargo run -- run` to see per-condition evaluation logs
- Start the engine before 9:30 ET so the open-price baseline gets captured

---

## Security notes

- `data/etrade_tokens.json` is written with `0600` permissions (owner read/write only)
- `data/` and `.env` are in `.gitignore` — never commit either
- Tokens expire nightly so exposure window is limited to the current trading day
