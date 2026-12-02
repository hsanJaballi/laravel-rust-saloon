//! Ports of Saloon's `ConfigTest`, `RequestTest`, `AcceptsJson`, `HasApiVersion` and `HasTimeout`
//! behaviour, plus `AlwaysThrowOnErrors` and `RequestExceptionTest`.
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
        "https://api.example.com/".to_owned()
    }
    fn headers(&self) -> Vec<(String, String)> {
        vec![("x-tenant".into(), "acme".into()), ("x-locale".into(), "en".into())]
    }
    fn config(&self) -> Config {
        self.config.clone()
    }
}

struct Items {
    config: Config,
}
impl Request for Items {
    fn method(&self) -> Method {
        Method::GET
    }
    fn endpoint(&self) -> String {
        "/items".to_owned()
    }
    fn headers(&self) -> Vec<(String, String)> {
        vec![("x-locale".into(), "fr".into())]
    }
    fn config(&self) -> Config {
        self.config.clone()
    }
}

fn api(config: Config) -> Api {
    Api { config }
}

#[laravel::test(app = common::create)]
async fn connector_headers_merge_with_request_headers_winning(_app: Application) {
    let mock = MockClient::new()
        .add("api.example.com/items", MockResponse::status(200))
        .activate();
    api(Config::default())
        .send(&Items {
            config: Config::default(),
        })
        .await
        .unwrap();

    mock.assert_sent(|request| request.header("x-tenant") == Some("acme") && request.header("x-locale") == Some("fr"));
}

#[laravel::test(app = common::create)]
async fn base_url_trailing_slash_and_endpoint_slash_join_once(_app: Application) {
    let mock = MockClient::new()
        .add("api.example.com/items", MockResponse::status(200))
        .activate();
    api(Config::default())
        .send(&Items {
            config: Config::default(),
        })
        .await
        .unwrap();
    mock.assert_sent(|request| request.url() == "https://api.example.com/items");
}

#[laravel::test(app = common::create)]
async fn accepts_json_sets_accept_header(_app: Application) {
    let mock = MockClient::new()
        .add("api.example.com/items", MockResponse::status(200))
        .activate();
    api(Config {
        accept_json: Some(true),
        ..Config::default()
    })
    .send(&Items {
        config: Config::default(),
    })
    .await
    .unwrap();
    mock.assert_sent(|request| request.header("accept") == Some("application/json"));
}

#[laravel::test(app = common::create)]
async fn api_version_header_is_sent(_app: Application) {
    let mock = MockClient::new()
        .add("api.example.com/items", MockResponse::status(200))
        .activate();
    api(Config {
        api_version: Some(("x-api-version".into(), "2024-06-01".into())),
        ..Config::default()
    })
    .send(&Items {
        config: Config::default(),
    })
    .await
    .unwrap();
    mock.assert_sent(|request| request.header("x-api-version") == Some("2024-06-01"));
}

#[laravel::test(app = common::create)]
async fn request_config_overrides_connector_config(_app: Application) {
    let connector = api(Config {
        throw_on_error: Some(true),
        ..Config::default()
    });
    let mock = MockClient::new()
        .add("api.example.com/items", MockResponse::status(404))
        .activate();

    let response = connector
        .send(&Items {
            config: Config {
                throw_on_error: Some(false),
                ..Config::default()
            },
        })
        .await
        .expect("request-level throw_on_error=false wins");
    assert_eq!(response.status(), 404);
    mock.assert_sent_count(1);
}

#[laravel::test(app = common::create)]
async fn always_throw_on_errors_raises_status_error(_app: Application) {
    let connector = api(Config {
        throw_on_error: Some(true),
        ..Config::default()
    });
    let _mock = MockClient::new()
        .add("api.example.com/items", MockResponse::status(503))
        .activate();

    match connector
        .send(&Items {
            config: Config::default(),
        })
        .await
    {
        Err(Error::Status(response)) => {
            assert!(response.server_error());
            assert_eq!(response.status(), 503);
        }
        other => panic!("expected a status error, got {other:?}"),
    }
}

#[laravel::test(app = common::create)]
async fn client_error_is_not_thrown_by_default(_app: Application) {
    let _mock = MockClient::new()
        .add("api.example.com/items", MockResponse::status(422))
        .activate();
    let response = api(Config::default())
        .send(&Items {
            config: Config::default(),
        })
        .await
        .unwrap();
    assert!(response.client_error());
    assert!(response.throw().is_err());
}

#[laravel::test(app = common::create)]
async fn request_timeout_and_delay_are_applied(_app: Application) {
    let mock = MockClient::new()
        .add("api.example.com/items", MockResponse::status(200))
        .activate();
    let started = Instant::now();
    api(Config::default())
        .send(&Items {
            config: Config {
                delay: Some(Duration::from_millis(150)),
                timeout: Some(Duration::from_secs(3)),
                ..Config::default()
            },
        })
        .await
        .unwrap();
    assert!(started.elapsed() >= Duration::from_millis(150), "delay was not applied");
    mock.assert_sent_count(1);
}

#[test]
fn config_merge_prefers_the_override() {
    let base = Config {
        tries: Some(3),
        timeout: Some(Duration::from_secs(5)),
        ..Config::default()
    };
    let over = Config {
        timeout: Some(Duration::from_secs(1)),
        ..Config::default()
    };
    let merged = base.merged(&over);
    assert_eq!(merged.tries, Some(3));
    assert_eq!(merged.timeout, Some(Duration::from_secs(1)));
    assert_eq!(merged.max_attempts(), 3);
    assert_eq!(Config::default().max_attempts(), 1);
}
