//! Ports of Saloon's pagination plugin tests: paged, limit/offset, cursor, custom rules,
//! counting, concurrent pagination and the infinite loop guard.
mod common;

use http::Method;
use laravel::Application;
use laravel_saloon::pagination::{CursorRule, OffsetRule, PagedRule, Paginator};
use laravel_saloon::prelude::*;
use laravel_saloon::{Error, MockClient, MockResponse};
use serde_json::json;

struct Api;
impl Connector for Api {
    fn base_url(&self) -> String {
        "https://api.example.com".to_owned()
    }
}

struct Songs;
impl Request for Songs {
    fn method(&self) -> Method {
        Method::GET
    }
    fn endpoint(&self) -> String {
        "songs".to_owned()
    }
}

#[laravel::test(app = common::create)]
async fn paged_pagination_collects_items_across_pages(_app: Application) {
    let mock = MockClient::new()
        .sequence(
            "api.example.com/songs",
            [
                MockResponse::json(json!({ "items": ["a", "b"], "total_pages": 2 })),
                MockResponse::json(json!({ "items": ["c"], "total_pages": 2 })),
            ],
        )
        .activate();

    let rule = PagedRule {
        items_key: Some("items".into()),
        total_pages_key: Some("total_pages".into()),
        ..PagedRule::default()
    };
    let api = Api;
    let request = Songs;
    let items = Paginator::new(&api, &request, rule).items().await.unwrap();

    assert_eq!(items, vec![json!("a"), json!("b"), json!("c")]);
    mock.assert_sent(|request| request.url().contains("page=1"));
    mock.assert_sent(|request| request.url().contains("page=2"));
    mock.assert_sent_count(2);
}

#[laravel::test(app = common::create)]
async fn paged_pagination_stops_on_empty_page(_app: Application) {
    let mock = MockClient::new()
        .sequence(
            "api.example.com/songs",
            [
                MockResponse::json(json!([1, 2])),
                MockResponse::json(json!([3])),
                MockResponse::json(json!([])),
            ],
        )
        .activate();

    let api = Api;
    let request = Songs;
    let items = Paginator::new(&api, &request, PagedRule::default())
        .items()
        .await
        .unwrap();

    assert_eq!(items.len(), 3);
    mock.assert_sent_count(3);
}

#[laravel::test(app = common::create)]
async fn offset_pagination_advances_offset_until_short_page(_app: Application) {
    let mock = MockClient::new()
        .sequence(
            "api.example.com/songs",
            [MockResponse::json(json!([1, 2])), MockResponse::json(json!([3]))],
        )
        .activate();

    let api = Api;
    let request = Songs;
    let items = Paginator::new(&api, &request, OffsetRule::new(2))
        .items()
        .await
        .unwrap();

    assert_eq!(items.len(), 3);
    mock.assert_sent(|request| request.url().contains("limit=2") && request.url().contains("offset=0"));
    mock.assert_sent(|request| request.url().contains("offset=2"));
}

#[laravel::test(app = common::create)]
async fn cursor_pagination_follows_next_cursor(_app: Application) {
    let mock = MockClient::new()
        .sequence(
            "api.example.com/songs",
            [
                MockResponse::json(json!({ "data": ["x"], "meta": { "next": "abc" } })),
                MockResponse::json(json!({ "data": ["y"], "meta": { "next": null } })),
            ],
        )
        .activate();

    let api = Api;
    let request = Songs;
    let rule = CursorRule {
        items_key: Some("data".into()),
        ..CursorRule::new("meta.next")
    };
    let items = Paginator::new(&api, &request, rule).items().await.unwrap();

    assert_eq!(items, vec![json!("x"), json!("y")]);
    mock.assert_sent(|request| request.url().contains("cursor=abc"));
}

#[laravel::test(app = common::create)]
async fn infinite_loop_is_detected(_app: Application) {
    let _mock = MockClient::new()
        .add("api.example.com/songs", MockResponse::json(json!(["same"])))
        .activate();

    let api = Api;
    let request = Songs;
    let result = Paginator::new(&api, &request, PagedRule::default()).items().await;

    match result {
        Err(Error::Pagination(message)) => assert!(message.contains("infinite loop")),
        other => panic!("expected an infinite loop error, got {other:?}"),
    }
}

#[laravel::test(app = common::create)]
async fn infinite_loop_detection_can_be_disabled(_app: Application) {
    let mock = MockClient::new()
        .sequence(
            "api.example.com/songs",
            [
                MockResponse::json(json!(["same"])),
                MockResponse::json(json!(["same"])),
                MockResponse::json(json!(["same"])),
                MockResponse::json(json!(["same"])),
                MockResponse::json(json!(["same"])),
                MockResponse::json(json!([])),
            ],
        )
        .activate();

    let api = Api;
    let request = Songs;
    let items = Paginator::new(&api, &request, PagedRule::default())
        .detect_infinite_loop(false)
        .items()
        .await
        .unwrap();

    assert_eq!(items.len(), 5);
    mock.assert_sent_count(6);
}

#[laravel::test(app = common::create)]
async fn concurrent_pagination_fetches_remaining_pages(_app: Application) {
    let mock = MockClient::new()
        .sequence(
            "api.example.com/songs",
            [
                MockResponse::json(json!({ "items": [1], "total_pages": 3 })),
                MockResponse::json(json!({ "items": [2], "total_pages": 3 })),
                MockResponse::json(json!({ "items": [3], "total_pages": 3 })),
            ],
        )
        .activate();

    let api = Api;
    let request = Songs;
    let rule = PagedRule {
        items_key: Some("items".into()),
        total_pages_key: Some("total_pages".into()),
        ..PagedRule::default()
    };
    let pages = Paginator::new(&api, &request, rule).concurrently(2).await.unwrap();

    assert_eq!(pages.len(), 3);
    mock.assert_sent_count(3);
}

#[laravel::test(app = common::create)]
async fn concurrent_pagination_needs_total_pages(_app: Application) {
    let _mock = MockClient::new()
        .add("api.example.com/songs", MockResponse::json(json!([1])))
        .activate();

    let api = Api;
    let request = Songs;
    let result = Paginator::new(&api, &request, PagedRule::default())
        .concurrently(2)
        .await;
    assert!(matches!(result, Err(Error::Pagination(_))));
}
