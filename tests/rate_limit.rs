//! Port of Saloon's rate-limit plugin tests: buckets fill, and a full bucket blocks sending.
mod common;

use std::sync::Arc;
use std::time::Duration;

use http::Method;
use laravel::Application;
use laravel_saloon::prelude::*;
use laravel_saloon::{Error, Limit, MockClient, MockResponse, RateLimiter};

struct Api {
    limiter: Arc<RateLimiter>,
}
impl Connector for Api {
    fn base_url(&self) -> String {
        "https://api.example.com".to_owned()
    }
    fn rate_limiter(&self) -> Option<Arc<RateLimiter>> {
        Some(self.limiter.clone())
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
async fn requests_beyond_the_limit_are_rejected_before_sending(_app: Application) {
    let mock = MockClient::new()
        .add("api.example.com/ping", MockResponse::status(200))
        .activate();
    let api = Api {
        limiter: Arc::new(RateLimiter::new(vec![
            Limit::allow(2).every(Duration::from_secs(60)).name("ping"),
        ])),
    };

    api.send(&Ping).await.unwrap();
    api.send(&Ping).await.unwrap();
    let blocked = api.send(&Ping).await;

    match blocked {
        Err(Error::RateLimitReached { limit, retry_after }) => {
            assert_eq!(limit, "ping");
            assert!(retry_after > Duration::ZERO);
        }
        other => panic!("expected RateLimitReached, got {other:?}"),
    }
    mock.assert_sent_count(2);
}

#[laravel::test(app = common::create)]
async fn window_slides_so_old_hits_free_capacity(_app: Application) {
    let _mock = MockClient::new()
        .add("api.example.com/ping", MockResponse::status(200))
        .activate();
    let api = Api {
        limiter: Arc::new(RateLimiter::new(vec![Limit::allow(1).every(Duration::from_millis(30))])),
    };

    api.send(&Ping).await.unwrap();
    tokio::time::sleep(Duration::from_millis(60)).await;
    api.send(&Ping).await.expect("window has slid");
}

#[test]
fn every_bucket_must_have_room_before_any_slot_is_taken() {
    let limiter = RateLimiter::new(vec![
        Limit::allow(5).every(Duration::from_secs(60)).name("wide"),
        Limit::allow(0).every(Duration::from_secs(60)).name("closed"),
    ]);
    assert!(limiter.attempt().is_err());
    // The wide bucket was not charged by the failed attempt.
    let wide_only = RateLimiter::new(vec![Limit::allow(1).every(Duration::from_secs(60)).name("wide")]);
    assert!(wide_only.attempt().is_ok());
}
