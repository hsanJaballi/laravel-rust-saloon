//! Saloon `Response`: an owned, buffered HTTP response with typed accessors.

use std::borrow::Cow;

use bytes::Bytes;
use http::{HeaderMap, StatusCode};
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::cache::CachedResponse;
use crate::error::{Error, Result};

/// A buffered response. Its body is read once, so every accessor is synchronous.
#[derive(Debug, Clone)]
pub struct Response {
    status: StatusCode,
    headers: HeaderMap,
    url: String,
    body: Bytes,
    cached: bool,
}

impl Response {
    pub(crate) fn from_framework(response: &laravel::http::client::Response) -> Self {
        Self {
            status: response.status(),
            headers: response.headers().clone(),
            url: response.url().to_owned(),
            body: response.bytes().clone(),
            cached: false,
        }
    }

    pub(crate) fn from_cache(cached: CachedResponse) -> Self {
        let mut response = cached.into_response();
        response.cached = true;
        response
    }

    /// Build a response directly, for fakes, fixtures and tests.
    pub fn new(status: StatusCode, headers: HeaderMap, url: impl Into<String>, body: impl Into<Bytes>) -> Self {
        Self {
            status,
            headers,
            url: url.into(),
            body: body.into(),
            cached: false,
        }
    }

    pub(crate) fn cached_snapshot(&self) -> CachedResponse {
        CachedResponse::from_response(self)
    }

    /// The HTTP status code.
    pub fn status(&self) -> StatusCode {
        self.status
    }

    /// True for 2xx.
    pub fn successful(&self) -> bool {
        self.status.is_success()
    }

    /// True for 3xx.
    pub fn redirect(&self) -> bool {
        self.status.is_redirection()
    }

    /// True for 4xx or 5xx.
    pub fn failed(&self) -> bool {
        self.status.is_client_error() || self.status.is_server_error()
    }

    /// True for 4xx.
    pub fn client_error(&self) -> bool {
        self.status.is_client_error()
    }

    /// True for 5xx.
    pub fn server_error(&self) -> bool {
        self.status.is_server_error()
    }

    /// Whether this response was served from the cache rather than the network.
    pub fn is_cached(&self) -> bool {
        self.cached
    }

    /// A response header by name.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|value| value.to_str().ok())
    }

    /// All response headers.
    pub fn headers(&self) -> &HeaderMap {
        &self.headers
    }

    /// The final URL, after redirects.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// The raw body bytes.
    pub fn body(&self) -> &Bytes {
        &self.body
    }

    /// The body as text, replacing invalid UTF-8.
    pub fn text(&self) -> Cow<'_, str> {
        String::from_utf8_lossy(&self.body)
    }

    /// Decode the body as JSON into `T`.
    pub fn json<T: DeserializeOwned>(&self) -> Result<T> {
        serde_json::from_slice(&self.body).map_err(|error| Error::Decode(error.to_string()))
    }

    /// Decode the body as a generic JSON value, or a single key path such as `data.items`.
    pub fn json_value(&self) -> Result<Value> {
        self.json()
    }

    /// Read a value at a dotted path such as `data.next_cursor`.
    pub fn json_path(&self, path: &str) -> Result<Option<Value>> {
        let mut value = self.json_value()?;
        for segment in path.split('.').filter(|segment| !segment.is_empty()) {
            value = match value {
                Value::Object(mut map) => match map.remove(segment) {
                    Some(next) => next,
                    None => return Ok(None),
                },
                Value::Array(mut items) => match segment.parse::<usize>().ok().filter(|i| *i < items.len()) {
                    Some(index) => items.swap_remove(index),
                    None => return Ok(None),
                },
                _ => return Ok(None),
            };
        }
        Ok(Some(value))
    }

    /// Decode the body as XML into a JSON-shaped value.
    pub fn xml(&self) -> Result<Value> {
        crate::xml::decode(&self.text())
    }

    /// Turn a 4xx or 5xx response into [`Error::Status`].
    pub fn throw(self) -> Result<Self> {
        if self.failed() {
            Err(Error::Status(Box::new(self)))
        } else {
            Ok(self)
        }
    }
}
