//! Request and response middleware, Saloon's `MiddlewarePipeline`.

use std::sync::Arc;

use laravel::http::client::PendingRequest;

use crate::response::Response;

type RequestHook = Arc<dyn Fn(PendingRequest) -> PendingRequest + Send + Sync>;
type ResponseHook = Arc<dyn Fn(Response) -> Response + Send + Sync>;

/// Ordered request and response hooks. Connector hooks run before request hooks.
#[derive(Clone, Default)]
pub struct Middleware {
    request: Vec<RequestHook>,
    response: Vec<ResponseHook>,
}

impl std::fmt::Debug for Middleware {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Middleware")
            .field("request_hooks", &self.request.len())
            .field("response_hooks", &self.response.len())
            .finish()
    }
}

impl Middleware {
    /// Add a hook that edits the outgoing request.
    pub fn on_request(mut self, hook: impl Fn(PendingRequest) -> PendingRequest + Send + Sync + 'static) -> Self {
        self.request.push(Arc::new(hook));
        self
    }

    /// Add a hook that sees, and may replace, each response.
    pub fn on_response(mut self, hook: impl Fn(Response) -> Response + Send + Sync + 'static) -> Self {
        self.response.push(Arc::new(hook));
        self
    }

    /// Append the hooks of `other` after this one's.
    pub fn then(mut self, other: &Middleware) -> Self {
        self.request.extend(other.request.iter().cloned());
        self.response.extend(other.response.iter().cloned());
        self
    }

    pub(crate) fn apply_request(&self, pending: PendingRequest) -> PendingRequest {
        self.request.iter().fold(pending, |pending, hook| hook(pending))
    }

    pub(crate) fn apply_response(&self, response: Response) -> Response {
        self.response.iter().fold(response, |response, hook| hook(response))
    }
}
