//! Saloon `Request`: an endpoint, method, and its per-request data.

use http::Method;

use crate::auth::Authenticator;
use crate::body::Body;
use crate::cache::CachePolicy;
use crate::config::Config;
use crate::error::Result;
use crate::middleware::Middleware;
use crate::response::Response;

/// One API call. Implement it on a struct per endpoint, as Saloon requests are written.
///
/// The trait is object-safe, so heterogeneous requests can be pooled as `Box<dyn Request>`.
pub trait Request: Send + Sync {
    /// The HTTP method.
    fn method(&self) -> Method;

    /// The endpoint, appended to the connector's base URL. An absolute URL is used as is.
    fn endpoint(&self) -> String;

    /// Headers for this request. They override the connector's headers.
    fn headers(&self) -> Vec<(String, String)> {
        Vec::new()
    }

    /// Query parameters for this request, appended to the connector's.
    fn query(&self) -> Vec<(String, String)> {
        Vec::new()
    }

    /// The request body.
    fn body(&self) -> Option<Body> {
        None
    }

    /// Per-request configuration, which overrides the connector's.
    fn config(&self) -> Config {
        Config::default()
    }

    /// Per-request middleware, run after the connector's.
    fn middleware(&self) -> Middleware {
        Middleware::default()
    }

    /// Per-request authenticator, which overrides the connector's.
    fn authenticator(&self) -> Option<Authenticator> {
        None
    }

    /// Cache this response under the policy's key (Saloon cache plugin's `Cacheable`).
    fn cache(&self) -> Option<CachePolicy> {
        None
    }
}

/// A request that also builds a typed value from its response (Saloon `createDtoFromResponse`).
pub trait DtoRequest: Request {
    /// The value produced from the response.
    type Dto: Send;

    /// Build the DTO. Called by [`crate::Connector::send_dto`].
    fn create_dto(&self, response: &Response) -> Result<Self::Dto>;
}

/// A request sent without a connector, to an absolute URL (Saloon `SoloRequest`).
#[derive(Debug, Clone)]
pub struct SoloRequest {
    method: Method,
    url: String,
    headers: Vec<(String, String)>,
    query: Vec<(String, String)>,
    body: Option<Body>,
    config: Config,
}

impl SoloRequest {
    /// A solo request with the given method and absolute URL.
    pub fn new(method: Method, url: impl Into<String>) -> Self {
        Self {
            method,
            url: url.into(),
            headers: Vec::new(),
            query: Vec::new(),
            body: None,
            config: Config::default(),
        }
    }

    /// Add a header.
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }

    /// Add a query parameter.
    pub fn query(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.query.push((name.into(), value.into()));
        self
    }

    /// Set the body.
    pub fn body(mut self, body: Body) -> Self {
        self.body = Some(body);
        self
    }

    /// Set the configuration.
    pub fn config(mut self, config: Config) -> Self {
        self.config = config;
        self
    }
}

impl Request for SoloRequest {
    fn method(&self) -> Method {
        self.method.clone()
    }
    fn endpoint(&self) -> String {
        self.url.clone()
    }
    fn headers(&self) -> Vec<(String, String)> {
        self.headers.clone()
    }
    fn query(&self) -> Vec<(String, String)> {
        self.query.clone()
    }
    fn body(&self) -> Option<Body> {
        self.body.clone()
    }
    fn config(&self) -> Config {
        self.config.clone()
    }
}

/// Wraps a request with extra query parameters. Paginators use it to add the page parameter.
pub(crate) struct WithQuery<'a, R: Request + ?Sized> {
    pub(crate) inner: &'a R,
    pub(crate) extra: Vec<(String, String)>,
}

impl<R: Request + ?Sized> Request for WithQuery<'_, R> {
    fn method(&self) -> Method {
        self.inner.method()
    }
    fn endpoint(&self) -> String {
        self.inner.endpoint()
    }
    fn headers(&self) -> Vec<(String, String)> {
        self.inner.headers()
    }
    fn query(&self) -> Vec<(String, String)> {
        let mut query = self.inner.query();
        query.extend(self.extra.iter().cloned());
        query
    }
    fn body(&self) -> Option<Body> {
        self.inner.body()
    }
    fn config(&self) -> Config {
        self.inner.config()
    }
    fn middleware(&self) -> Middleware {
        self.inner.middleware()
    }
    fn authenticator(&self) -> Option<Authenticator> {
        self.inner.authenticator()
    }
}
