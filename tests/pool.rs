//! Ports of Saloon's `PoolTest` and `AsyncRequestTest`.
mod common;

use http::Method;
use laravel::Application;
use laravel_saloon::prelude::*;
use laravel_saloon::{MockClient, MockResponse, Pool};
use serde_json::json;

struct Api;
impl Connector for Api {
    fn base_url(&self) -> String {
        "https://api.example.com".to_owned()
    }
}

struct Item(u32);
impl Request for Item {
    fn method(&self) -> Method {
        Method::GET
    }
    fn endpoint(&self) -> String {
        format!("items/{}", self.0)
    }
}

struct Other;
impl Request for Other {
    fn method(&self) -> Method {
        Method::POST
    }
    fn endpoint(&self) -> String {
        "other".to_owned()
    }
}

#[laravel::test(app = common::create)]
async fn pool_returns_results_in_request_order(_app: Application) {
    let mock = MockClient::new()
        .add("api.example.com/items/1", MockResponse::json(json!({ "id": 1 })))
        .add("api.example.com/items/2", MockResponse::json(json!({ "id": 2 })))
        .add("api.example.com/other", MockResponse::status(201))
        .activate();

    let results = Pool::new(&Api)
        .concurrency(2)
        .request(Item(1))
        .request(Item(2))
        .request(Other)
        .send()
        .await;

    assert_eq!(results.len(), 3);
    let ids: Vec<u64> = results
        .iter()
        .take(2)
        .map(|result| result.as_ref().unwrap().json_value().unwrap()["id"].as_u64().unwrap())
        .collect();
    assert_eq!(ids, vec![1, 2]);
    assert_eq!(results[2].as_ref().unwrap().status(), 201);
    mock.assert_sent_count(3);
}

#[laravel::test(app = common::create)]
async fn pool_reports_each_result_to_handler(_app: Application) {
    let mock = MockClient::new()
        .add("api.example.com/items/*", MockResponse::status(200))
        .activate();

    let mut seen = Vec::new();
    Pool::new(&Api)
        .request(Item(1))
        .request(Item(2))
        .request(Item(3))
        .send_each(|index, result| seen.push((index, result.is_ok())))
        .await;

    seen.sort();
    assert_eq!(seen, vec![(0, true), (1, true), (2, true)]);
    mock.assert_sent_count(3);
}
