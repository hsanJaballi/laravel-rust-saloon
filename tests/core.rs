mod common;

use http::Method;
use laravel::Application;
use laravel_saloon::prelude::*;
use laravel_saloon::{MockClient, MockResponse};
use serde_json::json;

struct GitHub;

impl Connector for GitHub {
    fn base_url(&self) -> String {
        "https://api.github.com".to_owned()
    }
}

struct GetUser {
    login: String,
}

impl Request for GetUser {
    fn method(&self) -> Method {
        Method::GET
    }
    fn endpoint(&self) -> String {
        format!("users/{}", self.login)
    }
}

#[laravel::test(app = common::create)]
async fn sends_to_base_url_and_endpoint(_app: Application) {
    let mock = MockClient::new()
        .add(
            "api.github.com/users/*",
            MockResponse::json(json!({ "login": "taylor" })),
        )
        .activate();

    let response = GitHub
        .send(&GetUser { login: "taylor".into() })
        .await
        .expect("request succeeds");

    assert!(response.successful());
    assert_eq!(response.json_value().unwrap()["login"], "taylor");
    mock.assert_sent(|request| request.url() == "https://api.github.com/users/taylor");
}
