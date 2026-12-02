//! Saloon for Laravel Rust.
//!
//! Saloon moves API calls into reusable classes. A [`Connector`] holds an API's base URL, headers,
//! authentication and middleware. Each endpoint is a [`Request`] type. Sending a request returns a
//! buffered [`Response`], or a typed value when the request implements [`DtoRequest`].
//!
//! Every request is sent through the application's `laravel::http::client`, so retries, timeouts,
//! hooks and `client::fake()` all apply. Register the application's client in `with_services`:
//!
//! ```ignore
//! Application::configure()
//!     .with_services(|app| {
//!         app.instance(laravel::http::client::Client::new());
//!     })
//! ```
//!
//! Plugins map to modules: [`pagination`] (pagination plugin), [`cache`] (caching plugin),
//! [`rate_limit`] (rate-limit plugin), [`xml`] (XML wrangler), [`lawman`] (architecture checks),
//! [`oauth2`] (OAuth2 grants), and [`mock`] (mocking and fixtures).

pub mod auth;
pub mod body;
pub mod cache;
pub mod config;
pub mod connector;
pub mod error;
pub mod lawman;
pub mod middleware;
pub mod mock;
pub mod oauth2;
pub mod pagination;
pub mod pool;
pub mod rate_limit;
pub mod request;
pub mod response;
pub mod xml;

pub use auth::Authenticator;
pub use body::{Body, FilePart, FileSource};
pub use cache::{ArrayCache, CacheDriver, CachePolicy, CachedResponse, LaravelCache};
pub use config::Config;
pub use connector::{Connector, NullConnector, send_solo};
pub use error::{Error, Result};
pub use middleware::Middleware;
pub use mock::{MockClient, MockResponse};
pub use oauth2::{OAuthAuthenticator, OAuthConfig, OAuthToken};
pub use pagination::{CursorRule, OffsetRule, PageRule, PagedRule, Paginator};
pub use pool::Pool;
pub use rate_limit::{Limit, RateLimiter};
pub use request::{DtoRequest, Request, SoloRequest};
pub use response::Response;

/// The types most integrations import.
pub mod prelude {
    pub use crate::{Authenticator, Body, Config, Connector, DtoRequest, Error, Middleware, Request, Response, Result};
    pub use http::Method;
}

/// The crate version.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
