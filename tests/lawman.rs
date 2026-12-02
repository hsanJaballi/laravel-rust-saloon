//! Port of the Lawman plugin's architecture expectations.
use http::Method;
use laravel_saloon::Authenticator;
use laravel_saloon::lawman::{expect_connector, expect_request};
use laravel_saloon::prelude::*;

struct Api;
impl Connector for Api {
    fn base_url(&self) -> String {
        "https://api.example.com".to_owned()
    }
    fn authenticator(&self) -> Option<Authenticator> {
        Some(Authenticator::Token("t".into()))
    }
}

struct Plain;
impl Connector for Plain {
    fn base_url(&self) -> String {
        "http://plain.example.com".to_owned()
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

#[test]
fn connector_expectations_pass_and_fail() {
    assert!(expect_connector(&Api).to_use_https().is_ok());
    assert!(
        expect_connector(&Api)
            .to_have_base_url("https://api.example.com")
            .is_ok()
    );
    assert!(expect_connector(&Api).to_authenticate().is_ok());
    assert!(expect_connector(&Plain).to_use_https().is_err());
    assert!(expect_connector(&Plain).to_authenticate().is_err());
    assert!(expect_connector(&Api).to_send_header("x-anything").is_err());
}

#[test]
fn request_expectations_pass_and_fail() {
    assert!(expect_request(&Ping).to_use_method(Method::GET).is_ok());
    assert!(expect_request(&Ping).to_use_method(Method::POST).is_err());
    assert!(expect_request(&Ping).to_have_endpoint("ping").is_ok());
    assert!(expect_request(&Ping).to_have_no_body().is_ok());
}
