//! Concurrent requests, the Saloon `Pool`.

use laravel::stream::{self, StreamExt};

use crate::connector::{Connector, dispatch};
use crate::error::Result;
use crate::request::Request;
use crate::response::Response;

/// Default number of requests in flight, as in Saloon.
pub const DEFAULT_CONCURRENCY: usize = 5;

/// A batch of requests sent with bounded concurrency.
pub struct Pool<'a, C: Connector> {
    connector: &'a C,
    requests: Vec<Box<dyn Request>>,
    concurrency: usize,
}

impl<'a, C: Connector> Pool<'a, C> {
    /// An empty pool on `connector`.
    pub fn new(connector: &'a C) -> Self {
        Self {
            connector,
            requests: Vec::new(),
            concurrency: DEFAULT_CONCURRENCY,
        }
    }

    /// Add a request. Requests may have different types.
    pub fn request(mut self, request: impl Request + 'static) -> Self {
        self.requests.push(Box::new(request));
        self
    }

    /// Maximum requests in flight.
    pub fn concurrency(mut self, concurrency: usize) -> Self {
        self.concurrency = concurrency.max(1);
        self
    }

    /// Send every request. Results come back in the order the requests were added.
    pub async fn send(&self) -> Vec<Result<Response>> {
        let connector = self.connector;
        stream::iter(self.requests.iter())
            .map(move |request| dispatch(connector, request.as_ref()))
            .buffered(self.concurrency)
            .collect()
            .await
    }

    /// Send every request and hand each result to `handler` as it completes, with its index.
    pub async fn send_each(&self, mut handler: impl FnMut(usize, Result<Response>)) {
        let connector = self.connector;
        let mut results = stream::iter(self.requests.iter().enumerate())
            .map(move |(index, request)| async move { (index, dispatch(connector, request.as_ref()).await) })
            .buffer_unordered(self.concurrency);
        while let Some((index, result)) = results.next().await {
            handler(index, result);
        }
    }
}
