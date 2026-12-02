//! Port of Saloon's caching plugin tests: hits, misses, expiry, and driver storage.
mod common;

use std::sync::Arc;
use std::time::Duration;

use http::Method;
use laravel::Application;
use laravel_saloon::cache::{ArrayCache, CacheDriver, CachePolicy};
use laravel_saloon::prelude::*;
use laravel_saloon::{MockClient, MockResponse};
use serde_json::json;

struct Api {
    cache: Arc<ArrayCache>,
}
impl Connector for Api {
    fn base_url(&self) -> String {
        "https://api.example.com".to_owned()
    }
    fn cache_driver(&self) -> Option<Arc<dyn CacheDriver>> {
        Some(self.cache.clone())
    }
}

struct Catalogue {
    ttl: Duration,
}
impl Request for Catalogue {
    fn method(&self) -> Method {
        Method::GET
    }
    fn endpoint(&self) -> String {
        "catalogue".to_owned()
    }
    fn cache(&self) -> Option<CachePolicy> {
        Some(CachePolicy::new("catalogue", self.ttl))
    }
}

#[laravel::test(app = common::create)]
async fn second_request_is_served_from_cache(_app: Application) {
    let mock = MockClient::new()
        .add("api.example.com/catalogue", MockResponse::json(json!({ "count": 3 })))
        .activate();
    let api = Api {
        cache: Arc::new(ArrayCache::new()),
    };

    let first = api
        .send(&Catalogue {
            ttl: Duration::from_secs(60),
        })
        .await
        .unwrap();
    let second = api
        .send(&Catalogue {
            ttl: Duration::from_secs(60),
        })
        .await
        .unwrap();

    assert!(!first.is_cached());
    assert!(second.is_cached());
    assert_eq!(second.json_value().unwrap()["count"], 3);
    mock.assert_sent_count(1);
}

#[laravel::test(app = common::create)]
async fn cache_entries_expire(_app: Application) {
    let mock = MockClient::new()
        .add("api.example.com/catalogue", MockResponse::json(json!({ "count": 3 })))
        .activate();
    let api = Api {
        cache: Arc::new(ArrayCache::new()),
    };

    api.send(&Catalogue {
        ttl: Duration::from_millis(20),
    })
    .await
    .unwrap();
    tokio::time::sleep(Duration::from_millis(40)).await;
    let again = api
        .send(&Catalogue {
            ttl: Duration::from_millis(20),
        })
        .await
        .unwrap();

    assert!(!again.is_cached());
    mock.assert_sent_count(2);
}

#[laravel::test(app = common::create)]
async fn failed_responses_are_not_cached(_app: Application) {
    let mock = MockClient::new()
        .add("api.example.com/catalogue", MockResponse::status(500))
        .activate();
    let api = Api {
        cache: Arc::new(ArrayCache::new()),
    };

    api.send(&Catalogue {
        ttl: Duration::from_secs(60),
    })
    .await
    .unwrap();
    api.send(&Catalogue {
        ttl: Duration::from_secs(60),
    })
    .await
    .unwrap();
    mock.assert_sent_count(2);
}

#[tokio::test]
async fn array_cache_round_trips_and_forgets() {
    let cache = ArrayCache::new();
    let response = laravel_saloon::Response::new(
        http::StatusCode::OK,
        http::HeaderMap::new(),
        "https://example.test",
        b"body".to_vec(),
    );
    let snapshot = laravel_saloon::CachedResponse::from_response(&response);
    cache.put("k", snapshot, Duration::from_secs(60)).await.unwrap();
    let hit = cache.get("k").await.unwrap().expect("stored");
    assert_eq!(hit.into_response().text(), "body");
    cache.forget("k").await.unwrap();
    assert!(cache.get("k").await.unwrap().is_none());
}
