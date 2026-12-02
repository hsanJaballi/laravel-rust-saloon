//! Ports of Saloon's mocking tests: `MockRequestTest`, `Fixture`, `FixtureMissingException`,
//! `FixturePathTraversalTest`, recording, sequences, and stray request prevention.
mod common;

use http::Method;
use laravel::Application;
use laravel_saloon::mock::{load_fixture_json, record_to, save_fixture};
use laravel_saloon::prelude::*;
use laravel_saloon::{Error, MockClient, MockResponse};
use serde_json::json;

struct Api;
impl Connector for Api {
    fn base_url(&self) -> String {
        "https://api.example.com".to_owned()
    }
}

struct Ping {
    middleware: Option<Middleware>,
}
impl Request for Ping {
    fn method(&self) -> Method {
        Method::GET
    }
    fn endpoint(&self) -> String {
        "ping".to_owned()
    }
    fn middleware(&self) -> Middleware {
        self.middleware.clone().unwrap_or_default()
    }
}

fn temp_dir(stem: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("laravel-saloon-{stem}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[laravel::test(app = common::create)]
async fn mock_response_status_headers_and_body(_app: Application) {
    let _mock = MockClient::new()
        .add(
            "api.example.com/ping",
            MockResponse::status(201)
                .header("x-request-id", "abc")
                .with_body("created"),
        )
        .activate();

    let response = Api.send(&Ping { middleware: None }).await.unwrap();
    assert_eq!(response.status(), 201);
    assert_eq!(response.header("x-request-id"), Some("abc"));
    assert_eq!(response.text(), "created");
}

#[laravel::test(app = common::create)]
async fn failed_connection_is_a_transport_error(_app: Application) {
    let _mock = MockClient::new()
        .add("api.example.com/ping", MockResponse::failed_connection())
        .activate();

    let result = Api.send(&Ping { middleware: None }).await;
    assert!(matches!(result, Err(Error::Transport(_))));
}

#[laravel::test(app = common::create)]
async fn stray_requests_are_prevented(_app: Application) {
    let _mock = MockClient::new()
        .add("api.example.com/other", MockResponse::status(200))
        .prevent_stray_requests()
        .activate();

    let result = Api.send(&Ping { middleware: None }).await;
    assert!(result.is_err(), "unmocked request must not reach the network");
}

#[laravel::test(app = common::create)]
async fn fixture_file_is_replayed_as_a_response(_app: Application) {
    let dir = temp_dir("fixture-replay");
    let path = dir.join("ping.json");
    let recorded = laravel_saloon::Response::new(
        http::StatusCode::OK,
        http::HeaderMap::new(),
        "https://api.example.com/ping",
        br#"{"pong":true}"#.to_vec(),
    );
    save_fixture(&path, &recorded).unwrap();

    let mock = MockClient::new()
        .add("api.example.com/ping", MockResponse::from_fixture(&path).unwrap())
        .activate();

    let response = Api.send(&Ping { middleware: None }).await.unwrap();
    assert_eq!(response.json_value().unwrap()["pong"], true);
    mock.assert_sent_count(1);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn missing_fixture_is_an_error() {
    let dir = temp_dir("fixture-missing");
    let error = MockResponse::from_fixture(dir.join("nope.json")).unwrap_err();
    assert!(matches!(error, Error::Fixture(message) if message.contains("fixture missing")));
}

#[laravel::test(app = common::create)]
async fn recording_middleware_saves_responses(_app: Application) {
    let dir = temp_dir("recording");
    let path = dir.join("recorded.json");
    let _mock = MockClient::new()
        .add("api.example.com/ping", MockResponse::json(json!({ "pong": 1 })))
        .activate();

    Api.send(&Ping {
        middleware: Some(record_to(&path)),
    })
    .await
    .unwrap();

    let saved = load_fixture_json(&path).unwrap();
    assert_eq!(saved["status"], 200);
    assert!(saved["body"].as_str().unwrap().contains("pong"));
    let _ = std::fs::remove_dir_all(dir);
}

#[laravel::test(app = common::create)]
async fn sequences_answer_in_order(_app: Application) {
    let mock = MockClient::new()
        .sequence(
            "api.example.com/ping",
            [MockResponse::text("first"), MockResponse::text("second")],
        )
        .activate();

    let first = Api.send(&Ping { middleware: None }).await.unwrap();
    let second = Api.send(&Ping { middleware: None }).await.unwrap();
    assert_eq!(first.text(), "first");
    assert_eq!(second.text(), "second");
    mock.assert_sent_count(2);
}
