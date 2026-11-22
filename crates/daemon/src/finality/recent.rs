//! Transport reuse only. Callers MUST verify against the current durable head.
use super::*;
use std::{path::PathBuf, sync::Mutex, time::Instant};

struct Recent {
    directory: PathBuf,
    fingerprint: String,
    account: [u8; 32],
    received: Instant,
    bundle: Bundle,
}
static BUNDLE: Mutex<Option<Recent>> = Mutex::new(None);
impl Recent {
    fn matches(&self, config: &Config, account: [u8; 32], at: Instant) -> bool {
        self.directory == config.data_dir
            && self.account == account
            && config.trusted_profile_fingerprint.as_deref() == Some(self.fingerprint.as_str())
            && at
                .checked_duration_since(self.received)
                .is_some_and(|age| age < Duration::from_secs(2))
    }
}
pub(super) fn remember(config: &Config, account: [u8; 32], bundle: &Bundle) {
    if let (Some(fingerprint), Ok(mut cache)) = (&config.trusted_profile_fingerprint, BUNDLE.lock())
    {
        *cache = Some(Recent {
            directory: config.data_dir.clone(),
            fingerprint: fingerprint.clone(),
            account,
            received: Instant::now(),
            bundle: bundle.clone(),
        });
    }
}
pub(super) fn get(config: &Config, account: [u8; 32]) -> Option<Bundle> {
    let cache = BUNDLE.lock().ok()?;
    cache
        .as_ref()
        .filter(|r| r.matches(config, account, Instant::now()))
        .map(|r| r.bundle.clone())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn proof_hint_is_scoped_and_expires_monotonically() {
        let value: serde_json::Value = serde_json::from_str(include_str!("../../../../docs/public/evidence/completion-20261030-runtime-registry-active-bundles.json")).unwrap();
        let bundle: Bundle = serde_json::from_value(value["bundles"][0].clone()).unwrap();
        let mut config = Config::system();
        config.data_dir = "/tmp/first-peer".into();
        config.trusted_profile_fingerprint = Some("42".repeat(32));
        let at = Instant::now();
        let hint = Recent {
            directory: config.data_dir.clone(),
            fingerprint: "42".repeat(32),
            account: [1; 32],
            received: at,
            bundle,
        };
        assert!(hint.matches(&config, [1; 32], at));
        assert!(!hint.matches(&config, [2; 32], at));
        assert!(!hint.matches(&config, [1; 32], at + Duration::from_secs(2)));
        assert!(!hint.matches(&config, [1; 32], at - Duration::from_millis(1)));
        config.data_dir = "/tmp/other-peer".into();
        assert!(!hint.matches(&config, [1; 32], at));
        config.data_dir = hint.directory.clone();
        config.trusted_profile_fingerprint = Some("43".repeat(32));
        assert!(!hint.matches(&config, [1; 32], at));
    }
}
