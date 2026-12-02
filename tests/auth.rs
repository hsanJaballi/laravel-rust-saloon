//! Ports of Saloon's `AuthenticatesRequestsTest`, `MultiAuthenticator`, `QueryAuthenticator` and
//! the token, basic, and header authenticators.
mod common;

use http::Method;
use laravel::Application;
use laravel_saloon::prelude::*;
use laravel_saloon::{Authenticator, MockClient, MockResponse};

struct Secured {
    auth: Option<Authenticator>,
}
impl Connector for Secured {
    fn base_url(&self) -> String {
        "https://api.example.com".to_owned()
    }
    fn authenticator(&self) -> Option<Authenticator> {
        self.auth.clone()
    }
}

struct Me {
    auth: Option<Authenticator>,
}
impl Request for Me {
    fn method(&self) -> Method {
        Method::GET
    }
    fn endpoint(&self) -> String {
        "me".to_owned()
    }
    fn authenticator(&self) -> Option<Authenticator> {
        self.auth.clone()
    }
}

#[laravel::test(app = common::create)]
async fn token_authenticator_sets_bearer_header(_app: Application) {
    let mock = MockClient::new()
        .add("api.example.com/me", MockResponse::status(200))
        .activate();
    Secured {
        auth: Some(Authenticator::Token("abc".into())),
    }
    .send(&Me { auth: None })
    .await
    .unwrap();
    mock.assert_sent(|request| request.header("authorization") == Some("Bearer abc"));
}

#[laravel::test(app = common::create)]
async fn basic_authenticator_sets_basic_header(_app: Application) {
    let mock = MockClient::new()
        .add("api.example.com/me", MockResponse::status(200))
        .activate();
    Secured {
        auth: Some(Authenticator::Basic {
            username: "taylor".into(),
            password: "secret".into(),
        }),
    }
    .send(&Me { auth: None })
    .await
    .unwrap();
    mock.assert_sent(|request| {
        request
            .header("authorization")
            .is_some_and(|value| value.starts_with("Basic "))
    });
}

#[laravel::test(app = common::create)]
async fn header_authenticator_sets_custom_header(_app: Application) {
    let mock = MockClient::new()
        .add("api.example.com/me", MockResponse::status(200))
        .activate();
    Secured {
        auth: Some(Authenticator::Header {
            name: "x-api-key".into(),
            value: "key-1".into(),
        }),
    }
    .send(&Me { auth: None })
    .await
    .unwrap();
    mock.assert_sent(|request| request.header("x-api-key") == Some("key-1"));
}

#[laravel::test(app = common::create)]
async fn query_authenticator_appends_query_parameter(_app: Application) {
    let mock = MockClient::new()
        .add("api.example.com/me", MockResponse::status(200))
        .activate();
    Secured {
        auth: Some(Authenticator::Query {
            name: "api_key".into(),
            value: "key-2".into(),
        }),
    }
    .send(&Me { auth: None })
    .await
    .unwrap();
    mock.assert_sent(|request| request.url().contains("api_key=key-2"));
}

#[laravel::test(app = common::create)]
async fn multi_authenticator_applies_every_part(_app: Application) {
    let mock = MockClient::new()
        .add("api.example.com/me", MockResponse::status(200))
        .activate();
    Secured {
        auth: Some(Authenticator::Multi(vec![
            Authenticator::Token("abc".into()),
            Authenticator::Header {
                name: "x-tenant".into(),
                value: "acme".into(),
            },
        ])),
    }
    .send(&Me { auth: None })
    .await
    .unwrap();
    mock.assert_sent(|request| {
        request.header("authorization") == Some("Bearer abc") && request.header("x-tenant") == Some("acme")
    });
}

#[laravel::test(app = common::create)]
async fn request_authenticator_overrides_connector(_app: Application) {
    let mock = MockClient::new()
        .add("api.example.com/me", MockResponse::status(200))
        .activate();
    Secured {
        auth: Some(Authenticator::Token("connector".into())),
    }
    .send(&Me {
        auth: Some(Authenticator::Token("request".into())),
    })
    .await
    .unwrap();
    mock.assert_sent(|request| request.header("authorization") == Some("Bearer request"));
}

#[laravel::test(app = common::create)]
async fn no_authenticator_sends_no_authorization(_app: Application) {
    let mock = MockClient::new()
        .add("api.example.com/me", MockResponse::status(200))
        .activate();
    Secured { auth: None }.send(&Me { auth: None }).await.unwrap();
    mock.assert_sent(|request| request.header("authorization").is_none());
}
