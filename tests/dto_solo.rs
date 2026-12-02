//! Ports of Saloon's `DataObjectWrapperTest`, `SoloRequestTest`, and `BaseResourceTest`.
mod common;

use http::Method;
use laravel::Application;
use laravel_saloon::prelude::*;
use laravel_saloon::{MockClient, MockResponse, SoloRequest, send_solo};
use serde::Deserialize;
use serde_json::json;

struct Api;
impl Connector for Api {
    fn base_url(&self) -> String {
        "https://api.example.com".to_owned()
    }
}

#[derive(Debug, Deserialize, PartialEq)]
struct Song {
    name: String,
}

struct GetSong;
impl Request for GetSong {
    fn method(&self) -> Method {
        Method::GET
    }
    fn endpoint(&self) -> String {
        "song".to_owned()
    }
}
impl DtoRequest for GetSong {
    type Dto = Song;
    fn create_dto(&self, response: &Response) -> Result<Song> {
        response.json()
    }
}

#[laravel::test(app = common::create)]
async fn dto_request_builds_typed_value(_app: Application) {
    let _mock = MockClient::new()
        .add(
            "api.example.com/song",
            MockResponse::json(json!({ "name": "Lone Star" })),
        )
        .activate();
    let song = Api.send_dto(&GetSong).await.unwrap();
    assert_eq!(
        song,
        Song {
            name: "Lone Star".into()
        }
    );
}

#[laravel::test(app = common::create)]
async fn solo_request_uses_absolute_url_without_connector(_app: Application) {
    let mock = MockClient::new()
        .add("solo.example.com/ping", MockResponse::status(204))
        .activate();

    let solo = SoloRequest::new(Method::GET, "https://solo.example.com/ping").header("x-solo", "1");
    let response = send_solo(&solo).await.unwrap();

    assert_eq!(response.status(), 204);
    mock.assert_sent(|request| {
        request.header("x-solo") == Some("1") && request.url() == "https://solo.example.com/ping"
    });
}
