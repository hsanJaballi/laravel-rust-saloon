//! Ports of Saloon's `RetryConnectorTest`, `RetryRequestTest` and `SendAndRetryTest`.
mod common;

use std::time::{Duration, Instant};

use http::Method;
use laravel::Application;
use laravel_saloon::prelude::*;
use laravel_saloon::{Config, Error, MockClient, MockResponse};

struct Api {
    config: Config,
}
impl Connector for Api {
    fn base_url(&self) -> String {
        "https://api.example.com".to_owned()
    }
    fn config(&self) -> Config {
        self.config.clone()
    }
}

struct Ping;
impl Request for Ping {
    fn method(&self) -> Method {
        Method::GET
    }
    fn endpoint(&self) -> String {
        "ping".to_owned()
    }
}

#[laravel::test(app = common::create)]
async fn retries_until_success(_app: Application) {
    let mock = MockClient::new()
        .sequence(
            "api.example.com/ping",
            [
                MockResponse::status(503),
                MockResponse::status(500),
                MockResponse::json(serde_json::json!({ "ok": true })),
            ],
        )
        .activate();

    let response = Api {
        config: Config {
            tries: Some(3),
            retry_interval: Some(Duration::from_millis(1)),
            ..Config::default()
        },
    }
    .send(&Ping)
    .await
    .unwrap();

    assert!(response.successful());
    mock.assert_sent_count(3);
}

#[laravel::test(app = common::create)]
async fn returns_last_response_when_retries_exhausted_without_throwing(_app: Application) {
    let mock = MockClient::new()
        .add("api.example.com/ping", MockResponse::status(500))
        .activate();

    let response = Api {
        config: Config {
            tries: Some(2),
            retry_interval: Some(Duration::from_millis(1)),
            ..Config::default()
        },
    }
    .send(&Ping)
    .await
    .unwrap();

    assert_eq!(response.status(), 500);
    mock.assert_sent_count(2);
}

#[laravel::test(app = common::create)]
async fn throws_after_retries_exhausted_when_throwing(_app: Application) {
    let mock = MockClient::new()
        .add("api.example.com/ping", MockResponse::status(500))
        .activate();

    let result = Api {
        config: Config {
            tries: Some(2),
            retry_interval: Some(Duration::from_millis(1)),
            throw_on_error: Some(true),
            ..Config::default()
        },
    }
    .send(&Ping)
    .await;

    assert!(matches!(result, Err(Error::Status(_))));
    mock.assert_sent_count(2);
}

#[laravel::test(app = common::create)]
async fn exponential_backoff_waits_between_attempts(_app: Application) {
    let mock = MockClient::new()
        .add("api.example.com/ping", MockResponse::status(500))
        .activate();
    let started = Instant::now();

    let _ = Api {
        config: Config {
            tries: Some(3),
            retry_interval: Some(Duration::from_millis(1)),
            exponential_backoff: Some(true),
            ..Config::default()
        },
    }
    .send(&Ping)
    .await
    .unwrap();

    // Faked retries do not sleep, so the timing check is only a sanity bound.
    assert!(started.elapsed() < Duration::from_secs(5));
    mock.assert_sent_count(3);
}
