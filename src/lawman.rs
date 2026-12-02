//! Architecture expectations for connectors and requests, the Lawman plugin's checks.
//!
//! Lawman checks the shape of an integration (its base URL, its methods, its authentication)
//! in tests, without sending anything. Each check returns `Err` with a readable message.

use http::Method;

use crate::connector::Connector;
use crate::request::Request;

/// Expectations on a connector.
pub struct ConnectorExpectation<'a, C: Connector> {
    connector: &'a C,
}

/// Start expectations for a connector.
pub fn expect_connector<C: Connector>(connector: &C) -> ConnectorExpectation<'_, C> {
    ConnectorExpectation { connector }
}

impl<C: Connector> ConnectorExpectation<'_, C> {
    /// The base URL must use HTTPS.
    pub fn to_use_https(&self) -> Result<(), String> {
        let base = self.connector.base_url();
        if base.starts_with("https://") {
            Ok(())
        } else {
            Err(format!("base URL `{base}` is not HTTPS"))
        }
    }

    /// The base URL must equal `expected`.
    pub fn to_have_base_url(&self, expected: &str) -> Result<(), String> {
        let base = self.connector.base_url();
        if base == expected {
            Ok(())
        } else {
            Err(format!("expected base URL `{expected}`, found `{base}`"))
        }
    }

    /// The connector must send a header on every request.
    pub fn to_send_header(&self, name: &str) -> Result<(), String> {
        if self
            .connector
            .headers()
            .iter()
            .any(|(key, _)| key.eq_ignore_ascii_case(name))
        {
            Ok(())
        } else {
            Err(format!("connector does not send header `{name}`"))
        }
    }

    /// The connector must have an authenticator.
    pub fn to_authenticate(&self) -> Result<(), String> {
        if self.connector.authenticator().is_some() {
            Ok(())
        } else {
            Err("connector has no authenticator".to_owned())
        }
    }
}

/// Expectations on a request.
pub struct RequestExpectation<'a, R: Request + ?Sized> {
    request: &'a R,
}

/// Start expectations for a request.
pub fn expect_request<R: Request + ?Sized>(request: &R) -> RequestExpectation<'_, R> {
    RequestExpectation { request }
}

impl<R: Request + ?Sized> RequestExpectation<'_, R> {
    /// The method must equal `expected`.
    pub fn to_use_method(&self, expected: Method) -> Result<(), String> {
        let method = self.request.method();
        if method == expected {
            Ok(())
        } else {
            Err(format!("expected {expected}, found {method}"))
        }
    }

    /// The endpoint must equal `expected`.
    pub fn to_have_endpoint(&self, expected: &str) -> Result<(), String> {
        let endpoint = self.request.endpoint();
        if endpoint == expected {
            Ok(())
        } else {
            Err(format!("expected endpoint `{expected}`, found `{endpoint}`"))
        }
    }

    /// The request must not carry a body.
    pub fn to_have_no_body(&self) -> Result<(), String> {
        if self.request.body().is_none() {
            Ok(())
        } else {
            Err("request has a body".to_owned())
        }
    }
}
