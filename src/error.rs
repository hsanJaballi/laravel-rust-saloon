//! Error type for Saloon requests, mirroring Saloon's `RequestException` family.

use std::time::Duration;

use crate::response::Response;

/// Result alias used throughout the crate.
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Everything that can go wrong while sending a Saloon request.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A 4xx or 5xx response, raised when throwing on errors. Saloon's `RequestException`,
    /// `ClientException`, `ServerException` and the per-status exceptions.
    #[error("the request failed with status {}", .0.status().as_u16())]
    Status(Box<Response>),

    /// The request never produced a response (connection, TLS, timeout or invalid request).
    /// Saloon's `FatalRequestException`.
    #[error(transparent)]
    Transport(Box<laravel::http::client::Error>),

    /// The body could not be decoded into the requested type. Saloon's `DecodeException`.
    #[error("could not decode the response: {0}")]
    Decode(String),

    /// A rate limit bucket is full. Saloon's `RateLimitReachedException`.
    #[error("rate limit `{limit}` reached, retry after {retry_after:?}")]
    RateLimitReached { limit: String, retry_after: Duration },

    /// Pagination failed, for example an infinite loop was detected. Saloon's `PaginationException`.
    #[error("pagination failed: {0}")]
    Pagination(String),

    /// An OAuth2 grant or token refresh failed. Saloon's OAuth exceptions.
    #[error("OAuth2 error: {0}")]
    OAuth(String),

    /// A mock fixture or response could not be used. Saloon's `FixtureException` and friends.
    #[error("{0}")]
    Fixture(String),

    /// Anything else (cache backend, configuration, I/O).
    #[error("{0}")]
    Other(String),
}

impl From<laravel::http::client::Error> for Error {
    fn from(error: laravel::http::client::Error) -> Self {
        match error {
            laravel::http::client::Error::Status(response) => {
                Self::Status(Box::new(Response::from_framework(&response)))
            }
            other => Self::Transport(Box::new(other)),
        }
    }
}

impl From<serde_json::Error> for Error {
    fn from(error: serde_json::Error) -> Self {
        Self::Decode(error.to_string())
    }
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self::Other(error.to_string())
    }
}

impl Error {
    /// The failing response, when the error carries one.
    pub fn response(&self) -> Option<&Response> {
        match self {
            Self::Status(response) => Some(response),
            _ => None,
        }
    }

    /// True for connection, timeout and other failures that produced no response.
    pub fn is_fatal(&self) -> bool {
        matches!(self, Self::Transport(_))
    }

    /// True for 4xx responses.
    pub fn is_client_error(&self) -> bool {
        self.response().is_some_and(Response::client_error)
    }

    /// True for 5xx responses.
    pub fn is_server_error(&self) -> bool {
        self.response().is_some_and(Response::server_error)
    }
}
