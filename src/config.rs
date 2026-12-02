//! Saloon `Config`: per-connector and per-request options, merged with request values winning.

use std::time::Duration;

/// Options that shape how a request is sent.
///
/// Every field is optional. [`Config::merged`] lets the request's values override the connector's.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Config {
    /// Full response timeout.
    pub timeout: Option<Duration>,
    /// Connection timeout.
    pub connect_timeout: Option<Duration>,
    /// Sleep before sending (Saloon `DelayMiddleware`).
    pub delay: Option<Duration>,
    /// Maximum number of attempts, including the first (Saloon `$tries`).
    pub tries: Option<u32>,
    /// Pause between attempts (Saloon `$retryInterval`).
    pub retry_interval: Option<Duration>,
    /// Double the pause after each attempt.
    pub exponential_backoff: Option<bool>,
    /// Throw [`crate::Error::Status`] on 4xx and 5xx (Saloon `AlwaysThrowOnErrors`).
    pub throw_on_error: Option<bool>,
    /// Send `Accept: application/json` (Saloon `AcceptsJson`).
    pub accept_json: Option<bool>,
    /// Header that carries an API version, as `(name, value)` (Saloon `HasApiVersion`).
    pub api_version: Option<(String, String)>,
}

impl Config {
    /// Combine two configs. Values set on `other` win.
    pub fn merged(&self, other: &Config) -> Config {
        Config {
            timeout: other.timeout.or(self.timeout),
            connect_timeout: other.connect_timeout.or(self.connect_timeout),
            delay: other.delay.or(self.delay),
            tries: other.tries.or(self.tries),
            retry_interval: other.retry_interval.or(self.retry_interval),
            exponential_backoff: other.exponential_backoff.or(self.exponential_backoff),
            throw_on_error: other.throw_on_error.or(self.throw_on_error),
            accept_json: other.accept_json.or(self.accept_json),
            api_version: other.api_version.clone().or_else(|| self.api_version.clone()),
        }
    }

    /// Effective attempt count, never below one.
    pub fn max_attempts(&self) -> u32 {
        self.tries.unwrap_or(1).max(1)
    }

    /// Whether 4xx and 5xx responses become errors.
    pub fn throws_on_error(&self) -> bool {
        self.throw_on_error.unwrap_or(false)
    }
}
