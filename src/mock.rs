//! Mocking, the Saloon `MockClient`, `MockResponse`, `Fixture` and recording.
//!
//! Mocks are installed with the framework's `client::fake()`, so they intercept every request sent
//! through `laravel::http::client` during a test. Keep the returned [`HttpFake`] alive for as long as
//! the mocks should apply: dropping it restores real requests.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use laravel::http::client::{self, FakeHandler, HttpFake, Sequence};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{Error, Result};
use crate::middleware::Middleware;
use crate::response::Response;

/// A canned response: status, headers and body. Or a failed connection.
#[derive(Debug, Clone, Default)]
pub struct MockResponse {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    failed_connection: bool,
}

impl MockResponse {
    /// An empty response with the given status.
    pub fn status(status: u16) -> Self {
        Self {
            status,
            ..Self::default()
        }
    }

    /// A `200` with a JSON body.
    pub fn json(value: impl Serialize) -> Self {
        let body = serde_json::to_vec(&value).unwrap_or_default();
        Self {
            status: 200,
            headers: vec![("content-type".to_owned(), "application/json".to_owned())],
            body,
            ..Self::default()
        }
    }

    /// A `200` with a text body.
    pub fn text(body: impl Into<String>) -> Self {
        Self {
            status: 200,
            body: body.into().into_bytes(),
            ..Self::default()
        }
    }

    /// A response that never arrives, as an unreachable host would produce.
    pub fn failed_connection() -> Self {
        Self {
            failed_connection: true,
            ..Self::default()
        }
    }

    /// Set the status.
    pub fn with_status(mut self, status: u16) -> Self {
        self.status = status;
        self
    }

    /// Set the body as text.
    pub fn with_body(mut self, body: impl Into<String>) -> Self {
        self.body = body.into().into_bytes();
        self
    }

    /// Add a header.
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }

    /// Load a response from a fixture file. A missing file is an error, as in Saloon.
    pub fn from_fixture(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let text = std::fs::read_to_string(path)
            .map_err(|_| Error::Fixture(format!("fixture missing: {}", path.display())))?;
        let file: FixtureFile = serde_json::from_str(&text)
            .map_err(|error| Error::Fixture(format!("fixture {} is invalid: {error}", path.display())))?;
        Ok(Self {
            status: file.status,
            headers: file.headers.into_iter().collect(),
            body: file.body.into_bytes(),
            failed_connection: false,
        })
    }

    fn handler(&self) -> FakeHandler {
        if self.failed_connection {
            return client::failed_connection();
        }
        let mut response = client::response().status(self.status).body(self.body.clone());
        for (name, value) in &self.headers {
            response = response.header(name, value);
        }
        response.into()
    }
}

/// On-disk form of a recorded response.
#[derive(Debug, Serialize, Deserialize)]
pub struct FixtureFile {
    /// HTTP status code.
    pub status: u16,
    /// Response headers.
    pub headers: BTreeMap<String, String>,
    /// Response body, as text.
    pub body: String,
}

/// Save a response as a fixture file, creating parent directories.
pub fn save_fixture(path: impl AsRef<Path>, response: &Response) -> Result<()> {
    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let file = FixtureFile {
        status: response.status().as_u16(),
        headers: response
            .headers()
            .iter()
            .filter_map(|(name, value)| Some((name.as_str().to_owned(), value.to_str().ok()?.to_owned())))
            .collect(),
        body: response.text().into_owned(),
    };
    std::fs::write(path, serde_json::to_string_pretty(&file)?)?;
    Ok(())
}

/// Middleware that saves every response to `path` as a fixture, for later replay.
pub fn record_to(path: impl Into<PathBuf>) -> Middleware {
    let path = path.into();
    Middleware::default().on_response(move |response| {
        if let Err(error) = save_fixture(&path, &response) {
            tracing::warn!(%error, path = %path.display(), "could not record fixture");
        }
        response
    })
}

fn prefix_pattern(pattern: String) -> String {
    if pattern.ends_with('*') {
        pattern
    } else {
        format!("{pattern}*")
    }
}

enum Route {
    Single(MockResponse),
    Sequence(Vec<MockResponse>),
}

/// A set of URL-pattern mocks installed together.
///
/// A pattern matches from its first character to the end of the URL, with `*` as a wildcard. A pattern
/// without a trailing `*` is treated as a prefix, so `api.example.com/songs` also matches
/// `api.example.com/songs?page=2`. The framework's `client::fake().with` matches the whole tail.
#[derive(Default)]
pub struct MockClient {
    routes: Vec<(String, Route)>,
    prevent_stray: bool,
}

impl MockClient {
    /// An empty mock set.
    pub fn new() -> Self {
        Self::default()
    }

    /// Answer every request matching `pattern` with `response`.
    pub fn add(mut self, pattern: impl Into<String>, response: MockResponse) -> Self {
        self.routes
            .push((prefix_pattern(pattern.into()), Route::Single(response)));
        self
    }

    /// Answer requests matching `pattern` with each response in turn.
    pub fn sequence(mut self, pattern: impl Into<String>, responses: impl IntoIterator<Item = MockResponse>) -> Self {
        self.routes.push((
            prefix_pattern(pattern.into()),
            Route::Sequence(responses.into_iter().collect()),
        ));
        self
    }

    /// Fail any request that no mock answers, instead of sending it.
    pub fn prevent_stray_requests(mut self) -> Self {
        self.prevent_stray = true;
        self
    }

    /// Install the mocks. Keep the returned handle alive while they should apply.
    #[track_caller]
    pub fn activate(self) -> HttpFake {
        let mut fake = client::fake();
        for (pattern, route) in self.routes {
            fake = match route {
                Route::Single(response) => fake.with(&pattern, response.handler()),
                Route::Sequence(responses) => {
                    let sequence: Sequence = responses.iter().fold(client::sequence(), |sequence, response| {
                        sequence.push(response.handler())
                    });
                    fake.with(&pattern, sequence)
                }
            };
        }
        if self.prevent_stray {
            fake = fake.prevent_stray_requests();
        }
        fake
    }
}

/// Read a JSON value out of a fixture file, for assertions on recorded data.
pub fn load_fixture_json(path: impl AsRef<Path>) -> Result<Value> {
    let text = std::fs::read_to_string(path.as_ref())
        .map_err(|_| Error::Fixture(format!("fixture missing: {}", path.as_ref().display())))?;
    Ok(serde_json::from_str(&text)?)
}
