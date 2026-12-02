//! Response caching, the Saloon cache plugin.
//!
//! A request opts in by returning a [`CachePolicy`] from [`crate::Request::cache`]. The connector
//! supplies a [`CacheDriver`]: [`ArrayCache`] in memory, or [`LaravelCache`] over the framework's
//! `laravel::cache` stores.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use http::{HeaderMap, HeaderName, HeaderValue, StatusCode};
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::response::Response;

/// A boxed future for object-safe async trait methods.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Where and for how long a response is cached.
#[derive(Debug, Clone)]
pub struct CachePolicy {
    /// Cache key.
    pub key: String,
    /// Time to live.
    pub ttl: Duration,
}

impl CachePolicy {
    /// A policy with the given key and time to live.
    pub fn new(key: impl Into<String>, ttl: Duration) -> Self {
        Self { key: key.into(), ttl }
    }
}

/// A response in a form that can be stored.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedResponse {
    status: u16,
    headers: Vec<(String, String)>,
    url: String,
    body: Vec<u8>,
}

impl CachedResponse {
    pub fn from_response(response: &Response) -> Self {
        Self {
            status: response.status().as_u16(),
            headers: response
                .headers()
                .iter()
                .filter_map(|(name, value)| Some((name.as_str().to_owned(), value.to_str().ok()?.to_owned())))
                .collect(),
            url: response.url().to_owned(),
            body: response.body().to_vec(),
        }
    }

    pub fn into_response(self) -> Response {
        let mut headers = HeaderMap::new();
        for (name, value) in self.headers {
            if let (Ok(name), Ok(value)) = (HeaderName::from_bytes(name.as_bytes()), HeaderValue::from_str(&value)) {
                headers.append(name, value);
            }
        }
        Response::new(
            StatusCode::from_u16(self.status).unwrap_or(StatusCode::OK),
            headers,
            self.url,
            self.body,
        )
    }
}

/// Storage for cached responses.
pub trait CacheDriver: Send + Sync {
    /// Fetch a cached response.
    fn get<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<Option<CachedResponse>>>;

    /// Store a response for `ttl`.
    fn put<'a>(&'a self, key: &'a str, value: CachedResponse, ttl: Duration) -> BoxFuture<'a, Result<()>>;

    /// Remove a cached response.
    fn forget<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<()>>;
}

/// An in-process cache with per-entry expiry.
#[derive(Default)]
pub struct ArrayCache {
    entries: Mutex<HashMap<String, (Instant, CachedResponse)>>,
}

impl ArrayCache {
    /// An empty cache.
    pub fn new() -> Self {
        Self::default()
    }
}

impl CacheDriver for ArrayCache {
    fn get<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<Option<CachedResponse>>> {
        Box::pin(async move {
            let mut entries = self.entries.lock().map_err(|_| Error::Other("cache poisoned".into()))?;
            match entries.get(key) {
                Some((expires, value)) if *expires > Instant::now() => Ok(Some(value.clone())),
                Some(_) => {
                    entries.remove(key);
                    Ok(None)
                }
                None => Ok(None),
            }
        })
    }

    fn put<'a>(&'a self, key: &'a str, value: CachedResponse, ttl: Duration) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            let mut entries = self.entries.lock().map_err(|_| Error::Other("cache poisoned".into()))?;
            entries.insert(key.to_owned(), (Instant::now() + ttl, value));
            Ok(())
        })
    }

    fn forget<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            let mut entries = self.entries.lock().map_err(|_| Error::Other("cache poisoned".into()))?;
            entries.remove(key);
            Ok(())
        })
    }
}

/// A cache driver backed by the application's default `laravel::cache` store.
///
/// Requires an application context, so use it inside handlers, jobs and tests.
#[derive(Debug, Clone, Copy, Default)]
pub struct LaravelCache;

impl CacheDriver for LaravelCache {
    fn get<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<Option<CachedResponse>>> {
        Box::pin(async move {
            laravel::cache::get::<CachedResponse>(key)
                .await
                .map_err(|error| Error::Other(error.to_string()))
        })
    }

    fn put<'a>(&'a self, key: &'a str, value: CachedResponse, ttl: Duration) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            laravel::cache::put(key, value, laravel::time::ExactDuration::from(ttl))
                .await
                .map_err(|error| Error::Other(error.to_string()))
        })
    }

    fn forget<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            laravel::cache::forget(key)
                .await
                .map(|_| ())
                .map_err(|error| Error::Other(error.to_string()))
        })
    }
}
