use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::error::AppError;

const TOKEN_FILE: &str = "data/etrade_tokens.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccessToken {
    pub oauth_token: String,
    pub oauth_token_secret: String,
    /// UTC timestamp when this token was acquired
    pub acquired_at: DateTime<Utc>,
    /// Consumer key snapshot — detect key rotation
    pub consumer_key: String,
}

impl AccessToken {
    /// E*TRADE access tokens expire at midnight ET each day.
    /// We detect expiry by comparing the acquisition date to today's date in ET.
    pub fn is_expired(&self) -> bool {
        use chrono_tz::US::Eastern;
        let now_et = Utc::now().with_timezone(&Eastern);
        let acquired_et = self.acquired_at.with_timezone(&Eastern);
        acquired_et.date_naive() < now_et.date_naive()
    }
}

pub struct TokenStore {
    path: PathBuf,
}

impl TokenStore {
    pub fn new(path: impl AsRef<Path>) -> Self {
        Self {
            path: path.as_ref().to_path_buf(),
        }
    }

    pub fn default_path() -> Self {
        Self::new(TOKEN_FILE)
    }

    pub fn load(&self) -> Result<Option<AccessToken>, AppError> {
        if !self.path.exists() {
            return Ok(None);
        }
        let content = fs::read_to_string(&self.path)?;
        let token: AccessToken = serde_json::from_str(&content)?;
        Ok(Some(token))
    }

    /// Write the token atomically with 0600 permissions.
    pub fn save(&self, token: &AccessToken) -> Result<(), AppError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(token)?;

        // Place the tmp file in the same directory as the target so that
        // rename() is atomic (same filesystem). Using with_extension() on
        // the full path guarantees they share the same parent.
        let tmp = self.path.with_extension("tmp");
        fs::write(&tmp, &json)?;
        fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600))?;
        fs::rename(&tmp, &self.path)?;
        Ok(())
    }

    pub fn clear(&self) -> Result<(), AppError> {
        if self.path.exists() {
            fs::remove_file(&self.path)?;
        }
        Ok(())
    }

    /// Load the token only if it's not expired and matches the current consumer key.
    pub fn load_valid(&self, consumer_key: &str) -> Result<Option<AccessToken>, AppError> {
        let Some(token) = self.load()? else {
            return Ok(None);
        };
        if token.is_expired() {
            tracing::info!("Stored token expired (midnight ET rollover). Re-auth required.");
            return Ok(None);
        }
        if token.consumer_key != consumer_key {
            tracing::warn!("Consumer key changed. Discarding stale token.");
            return Ok(None);
        }
        Ok(Some(token))
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    fn make_token(acquired_at: DateTime<Utc>) -> AccessToken {
        AccessToken {
            oauth_token: "tok".into(),
            oauth_token_secret: "sec".into(),
            acquired_at,
            consumer_key: "key".into(),
        }
    }

    /// Each test gets a unique path based on thread ID so parallel tests
    /// never collide on the same file. Uses /tmp directly (guaranteed to
    /// exist on macOS/Linux) rather than std::env::temp_dir() which can
    /// return $TMPDIR values that may be unexpected in test environments.
    fn temp_store() -> (TokenStore, PathBuf) {
        let tid = format!("{:?}", std::thread::current().id());
        // ThreadId debug format is "ThreadId(N)" — strip punctuation for filename safety
        let safe = tid.chars().filter(|c| c.is_alphanumeric()).collect::<String>();
        let path = PathBuf::from("/tmp").join(format!("stock_alerts_test_{}.json", safe));
        (TokenStore::new(&path), path)
    }

    // ── is_expired ────────────────────────────────────────────────────────────

    #[test]
    fn token_acquired_today_is_not_expired() {
        let token = make_token(Utc::now());
        assert!(!token.is_expired(), "token acquired moments ago must not be expired");
    }

    #[test]
    fn token_acquired_yesterday_is_expired() {
        let yesterday = Utc::now() - chrono::Duration::days(1);
        let token = make_token(yesterday);
        assert!(token.is_expired(), "token acquired yesterday must be expired");
    }

    // ── save / load round-trip ────────────────────────────────────────────────

    #[test]
    fn save_and_load_round_trip() {
        let (store, path) = temp_store();
        let _ = fs::remove_file(&path);

        let token = make_token(Utc::now());
        store.save(&token).unwrap();

        let loaded = store.load().unwrap().expect("should find saved token");
        assert_eq!(loaded.oauth_token, token.oauth_token);
        assert_eq!(loaded.oauth_token_secret, token.oauth_token_secret);
        assert_eq!(loaded.consumer_key, token.consumer_key);

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn load_returns_none_when_file_missing() {
        let path = PathBuf::from("/tmp/stock_alerts_test_nonexistent_99999.json");
        let _ = fs::remove_file(&path);
        let store = TokenStore::new(&path);
        assert!(store.load().unwrap().is_none());
    }

    #[test]
    fn save_sets_0600_permissions() {
        let (store, path) = temp_store();
        let _ = fs::remove_file(&path);

        let token = make_token(Utc::now());
        store.save(&token).unwrap();

        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "token file must be owner-read/write only (0600)");

        let _ = fs::remove_file(&path);
    }

    // ── load_valid ────────────────────────────────────────────────────────────

    #[test]
    fn load_valid_returns_token_when_fresh_and_key_matches() {
        let (store, path) = temp_store();
        let _ = fs::remove_file(&path);

        store.save(&make_token(Utc::now())).unwrap();
        let result = store.load_valid("key").unwrap();
        assert!(result.is_some(), "fresh token with matching key must be returned");

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn load_valid_rejects_expired_token() {
        let (store, path) = temp_store();
        let _ = fs::remove_file(&path);

        let yesterday = Utc::now() - chrono::Duration::days(1);
        store.save(&make_token(yesterday)).unwrap();

        let result = store.load_valid("key").unwrap();
        assert!(result.is_none(), "expired token must be rejected");

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn load_valid_rejects_mismatched_consumer_key() {
        let (store, path) = temp_store();
        let _ = fs::remove_file(&path);

        store.save(&make_token(Utc::now())).unwrap(); // consumer_key = "key"

        let result = store.load_valid("different_key").unwrap();
        assert!(result.is_none(), "token with wrong consumer key must be rejected");

        let _ = fs::remove_file(&path);
    }
}
