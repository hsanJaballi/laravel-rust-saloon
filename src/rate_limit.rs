//! Rate limit buckets, the Saloon rate-limit plugin.
//!
//! A connector returns a [`RateLimiter`] from [`crate::Connector::rate_limiter`]. Every request
//! takes a slot in each bucket. When a bucket is full the request fails with
//! [`crate::Error::RateLimitReached`] before anything is sent.

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::error::{Error, Result};

/// A sliding-window limit: at most `max` requests in every `per` window.
#[derive(Debug, Clone)]
pub struct Limit {
    name: String,
    max: u32,
    per: Duration,
}

impl Limit {
    /// Allow `max` requests, with the window set by [`Limit::every`].
    pub fn allow(max: u32) -> Self {
        Self {
            name: "default".to_owned(),
            max,
            per: Duration::from_secs(60),
        }
    }

    /// Set the window length.
    pub fn every(mut self, per: Duration) -> Self {
        self.per = per;
        self
    }

    /// Name the bucket, used in errors and as its key.
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    /// The bucket name.
    pub fn bucket(&self) -> &str {
        &self.name
    }
}

/// A set of limits checked together.
#[derive(Debug, Default)]
pub struct RateLimiter {
    limits: Vec<Limit>,
    hits: Mutex<HashMap<String, VecDeque<Instant>>>,
}

impl RateLimiter {
    /// A limiter over the given buckets.
    pub fn new(limits: Vec<Limit>) -> Self {
        Self {
            limits,
            hits: Mutex::new(HashMap::new()),
        }
    }

    /// Take a slot in every bucket, or fail without taking any.
    pub fn attempt(&self) -> Result<()> {
        let now = Instant::now();
        let mut hits = self
            .hits
            .lock()
            .map_err(|_| Error::Other("rate limiter poisoned".into()))?;

        for limit in &self.limits {
            let window = hits.entry(limit.name.clone()).or_default();
            while window.front().is_some_and(|hit| now.duration_since(*hit) >= limit.per) {
                window.pop_front();
            }
            if window.len() as u32 >= limit.max {
                let retry_after = window
                    .front()
                    .map(|oldest| limit.per.saturating_sub(now.duration_since(*oldest)))
                    .unwrap_or(Duration::ZERO);
                return Err(Error::RateLimitReached {
                    limit: limit.name.clone(),
                    retry_after,
                });
            }
        }

        for limit in &self.limits {
            hits.entry(limit.name.clone()).or_default().push_back(now);
        }
        Ok(())
    }
}
