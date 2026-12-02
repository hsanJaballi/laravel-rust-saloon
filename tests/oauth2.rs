//! Ports of Saloon's OAuth2 tests: `AuthCodeFlowConnectorTest`,
//! `ClientCredentialsFlowConnectorTest`, `AbsoluteOAuthEndpointTest`, and refresh behaviour.
mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use http::Method;
use laravel::Application;
use laravel_saloon::oauth2::{self, OAuthAuthenticator, OAuthConfig, OAuthToken};
use laravel_saloon::prelude::*;
use laravel_saloon::{MockClient, MockResponse};
use serde_json::json;

fn config() -> OAuthConfig {
    OAuthConfig::new("client-id", "https://auth.example.com/oauth/token")
        .client_secret("client-secret")
        .redirect_uri("https://app.example.com/callback")
        .authorize_endpoint("https://auth.example.com/oauth/authorize")
        .default_scopes(["read", "write"])
}

#[test]
fn authorization_url_has_required_parameters() {
    let url = oauth2::authorization_url(&config(), &[], Some("state-1")).unwrap();
    assert!(url.starts_with("https://auth.example.com/oauth/authorize?"));
    assert!(url.contains("response_type=code"));
    assert!(url.contains("client_id=client-id"));
    assert!(url.contains("state=state-1"));
    assert!(url.contains("scope=read+write"));
}

#[test]
fn authorization_url_needs_an_authorize_endpoint() {
    let config = OAuthConfig::new("id", "https://auth.example.com/token");
    assert!(oauth2::authorization_url(&config, &[], None).is_err());
}

#[test]
fn token_response_is_parsed_with_expiry() {
    let token = OAuthToken::from_response(&json!({
        "access_token": "a1",
        "refresh_token": "r1",
        "expires_in": 3600,
        "token_type": "Bearer"
    }))
    .unwrap();
    assert_eq!(token.access_token, "a1");
    assert_eq!(token.refresh_token.as_deref(), Some("r1"));
    assert!(token.expires_at.is_some());
    assert!(!token.is_expired_within(Duration::from_secs(60)));
}

#[test]
fn token_response_without_access_token_fails() {
    assert!(OAuthToken::from_response(&json!({ "error": "bad" })).is_err());
}

#[laravel::test(app = common::create)]
async fn authorization_code_exchange_posts_form(_app: Application) {
    let mock = MockClient::new()
        .add(
            "auth.example.com/oauth/token",
            MockResponse::json(json!({ "access_token": "from-code", "refresh_token": "r", "expires_in": 3600 })),
        )
        .activate();

    let token = oauth2::access_token_from_code(&config(), "code-123").await.unwrap();
    assert_eq!(token.access_token, "from-code");
    mock.assert_sent(|request| {
        let body = String::from_utf8_lossy(request.body()).into_owned();
        body.contains("grant_type=authorization_code") && body.contains("code=code-123")
    });
}

#[laravel::test(app = common::create)]
async fn client_credentials_basic_uses_authorization_header(_app: Application) {
    let mock = MockClient::new()
        .add(
            "auth.example.com/oauth/token",
            MockResponse::json(json!({ "access_token": "cc" })),
        )
        .activate();

    let token = oauth2::client_credentials_basic(&config(), &[]).await.unwrap();
    assert_eq!(token.access_token, "cc");
    mock.assert_sent(|request| {
        request
            .header("authorization")
            .is_some_and(|value| value.starts_with("Basic "))
            && String::from_utf8_lossy(request.body()).contains("grant_type=client_credentials")
    });
}

#[laravel::test(app = common::create)]
async fn expired_token_is_refreshed_before_sending_and_reported(_app: Application) {
    let refreshed = Arc::new(Mutex::new(Vec::new()));
    let sink = refreshed.clone();

    let mock = MockClient::new()
        .add(
            "auth.example.com/oauth/token",
            MockResponse::json(json!({ "access_token": "fresh", "expires_in": 3600 })),
        )
        .add("api.example.com/me", MockResponse::status(200))
        .activate();

    let authenticator = OAuthAuthenticator::new(
        config(),
        OAuthToken::new("stale").with_refresh_token("refresh-1").expiring_at(0),
    )
    .on_refresh(move |token| sink.lock().unwrap().push(token.access_token.clone()));

    struct Api(OAuthAuthenticator);
    impl Connector for Api {
        fn base_url(&self) -> String {
            "https://api.example.com".to_owned()
        }
        fn authenticator(&self) -> Option<laravel_saloon::Authenticator> {
            Some(laravel_saloon::Authenticator::OAuth(self.0.clone()))
        }
    }
    struct Me;
    impl Request for Me {
        fn method(&self) -> Method {
            Method::GET
        }
        fn endpoint(&self) -> String {
            "me".to_owned()
        }
    }

    Api(authenticator.clone()).send(&Me).await.unwrap();

    assert_eq!(authenticator.access_token(), "fresh");
    assert_eq!(authenticator.token().refresh_token.as_deref(), Some("refresh-1"));
    assert_eq!(refreshed.lock().unwrap().as_slice(), ["fresh"]);
    mock.assert_sent(|request| request.header("authorization") == Some("Bearer fresh"));
}

#[laravel::test(app = common::create)]
async fn expired_token_without_refresh_token_fails(_app: Application) {
    let authenticator = OAuthAuthenticator::new(config(), OAuthToken::new("stale").expiring_at(0));
    let error = authenticator.ensure_fresh().await.unwrap_err();
    assert!(matches!(error, laravel_saloon::Error::OAuth(_)));
}
