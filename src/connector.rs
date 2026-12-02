//! Saloon `Connector`: a configured API client that sends requests.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use laravel::http::client::{Backoff, PendingRequest};
use laravel::time::ExactDuration;

use crate::auth::Authenticator;
use crate::cache::CacheDriver;
use crate::config::Config;
use crate::error::{Error, Result};
use crate::middleware::Middleware;
use crate::rate_limit::RateLimiter;
use crate::request::{DtoRequest, Request, SoloRequest};
use crate::response::Response;

/// An API integration: its base URL, shared headers, auth, and middleware.
///
/// Requests go through the application's `laravel::http::client`, so `client::fake()` intercepts
/// them in tests. Register the application's [`laravel::http::client::Client`] with
/// `app.instance(..)` in `with_services`, as the framework's HTTP guide describes.
pub trait Connector: Send + Sync {
    /// The API's base URL, such as `https://api.github.com`.
    fn base_url(&self) -> String;

    /// Headers sent with every request.
    fn headers(&self) -> Vec<(String, String)> {
        Vec::new()
    }

    /// Query parameters sent with every request.
    fn query(&self) -> Vec<(String, String)> {
        Vec::new()
    }

    /// Connector-wide configuration.
    fn config(&self) -> Config {
        Config::default()
    }

    /// The authenticator used for every request unless a request overrides it.
    fn authenticator(&self) -> Option<Authenticator> {
        None
    }

    /// Connector-wide middleware.
    fn middleware(&self) -> Middleware {
        Middleware::default()
    }

    /// Response cache backend, used by requests that return a [`crate::CachePolicy`].
    fn cache_driver(&self) -> Option<Arc<dyn CacheDriver>> {
        None
    }

    /// Rate limit buckets applied before every request.
    fn rate_limiter(&self) -> Option<Arc<RateLimiter>> {
        None
    }

    /// Send a request and return the buffered response.
    fn send<'a, R: Request + ?Sized>(&'a self, request: &'a R) -> impl Future<Output = Result<Response>> + Send + 'a
    where
        Self: Sized,
    {
        dispatch(self, request)
    }

    /// Send a request and build its typed DTO from the response.
    fn send_dto<'a, R: DtoRequest>(&'a self, request: &'a R) -> impl Future<Output = Result<R::Dto>> + Send + 'a
    where
        Self: Sized,
    {
        async move {
            let response = dispatch(self, request).await?;
            request.create_dto(&response)
        }
    }
}

/// A connector with no base URL, used for [`SoloRequest`]s.
#[derive(Debug, Clone, Copy, Default)]
pub struct NullConnector;

impl Connector for NullConnector {
    fn base_url(&self) -> String {
        String::new()
    }
}

/// Send a solo request, the connector-free counterpart of [`Connector::send`].
pub async fn send_solo(request: &SoloRequest) -> Result<Response> {
    dispatch(&NullConnector, request).await
}

pub(crate) fn join_url(base: &str, endpoint: &str) -> String {
    if endpoint.starts_with("http://") || endpoint.starts_with("https://") || base.is_empty() {
        return endpoint.to_owned();
    }
    if endpoint.is_empty() {
        return base.to_owned();
    }
    format!("{}/{}", base.trim_end_matches('/'), endpoint.trim_start_matches('/'))
}

/// The full send pipeline. Order: cache lookup, rate limit, delay, auth refresh, build,
/// send with retries, response middleware, throw-on-error, cache store.
pub(crate) async fn dispatch<C, R>(connector: &C, request: &R) -> Result<Response>
where
    C: Connector + ?Sized,
    R: Request + ?Sized,
{
    let config = connector.config().merged(&request.config());
    let policy = request.cache();
    let cache = connector.cache_driver();

    if let (Some(policy), Some(cache)) = (&policy, &cache)
        && let Some(hit) = cache.get(&policy.key).await?
    {
        return Ok(Response::from_cache(hit));
    }

    if let Some(limiter) = connector.rate_limiter() {
        limiter.attempt()?;
    }

    if let Some(delay) = config.delay {
        tokio::time::sleep(delay).await;
    }

    let auth = request.authenticator().or_else(|| connector.authenticator());
    if let Some(auth) = &auth {
        auth.prepare().await?;
    }

    let url = join_url(&connector.base_url(), &request.endpoint());
    let mut pending = laravel::http::client::request(request.method(), url);

    for (name, value) in connector.headers().into_iter().chain(request.headers()) {
        pending = pending.header(&name, value);
    }
    if let Some((name, value)) = &config.api_version {
        pending = pending.header(name, value);
    }
    if config.accept_json.unwrap_or(false) {
        pending = pending.accept_json();
    }

    let mut query = connector.query();
    query.extend(request.query());
    if !query.is_empty() {
        pending = pending.query(query);
    }

    if let Some(auth) = &auth {
        pending = auth.apply(pending);
    }
    if let Some(body) = request.body() {
        pending = body.apply(pending);
    }
    if let Some(timeout) = config.timeout {
        pending = pending.timeout(ExactDuration::from(timeout));
    }
    if let Some(connect) = config.connect_timeout {
        pending = pending.configure_transport(move |builder| builder.connect_timeout(connect));
    }

    let middleware = connector.middleware().then(&request.middleware());
    pending = middleware.apply_request(pending);

    let attempts = config.max_attempts();
    if attempts > 1 {
        pending = with_retries(pending, &config, attempts);
    }

    let response = match pending.send().await {
        Ok(response) => Response::from_framework(&response),
        Err(error) => match error.response() {
            Some(response) => Response::from_framework(response),
            None => return Err(error.into()),
        },
    };
    let response = middleware.apply_response(response);

    if response.failed() && config.throws_on_error() {
        return Err(Error::Status(Box::new(response)));
    }

    if let (Some(policy), Some(cache)) = (&policy, &cache)
        && response.successful()
    {
        cache.put(&policy.key, response.cached_snapshot(), policy.ttl).await?;
    }

    Ok(response)
}

fn with_retries(pending: PendingRequest, config: &Config, attempts: u32) -> PendingRequest {
    // The framework's `retry(times)` counts total attempts, including the first.
    let interval = config.retry_interval.unwrap_or(Duration::ZERO);
    let times = attempts;
    let pending = if config.exponential_backoff.unwrap_or(false) {
        pending.retry(times, Backoff::exponential(ExactDuration::from(interval)))
    } else {
        pending.retry(times, ExactDuration::from(interval))
    };
    // Status errors are only retried when the request ensures a successful status.
    pending.ensure_successful()
}
