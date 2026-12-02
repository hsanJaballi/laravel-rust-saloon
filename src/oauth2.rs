//! OAuth2 grants and token refresh, the Saloon `OAuth2` helpers.
//!
//! Supported grants: authorization code, client credentials (form body), and client credentials
//! with HTTP basic auth. [`OAuthAuthenticator`] holds a token, refreshes it before a request when it
//! has expired, and reports the refreshed token through `on_refresh` so it can be persisted.

use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::Value;

use crate::error::{Error, Result};

/// Endpoints and client credentials for an OAuth2 server.
#[derive(Debug, Clone, Default)]
pub struct OAuthConfig {
    /// Client identifier.
    pub client_id: String,
    /// Client secret, when the server issues one.
    pub client_secret: Option<String>,
    /// Redirect URI for the authorization code grant.
    pub redirect_uri: Option<String>,
    /// Scopes requested when none are given explicitly.
    pub default_scopes: Vec<String>,
    /// Authorization endpoint (authorization code grant).
    pub authorize_endpoint: Option<String>,
    /// Token endpoint.
    pub token_endpoint: String,
}

impl OAuthConfig {
    /// A config with a client ID and token endpoint.
    pub fn new(client_id: impl Into<String>, token_endpoint: impl Into<String>) -> Self {
        Self {
            client_id: client_id.into(),
            token_endpoint: token_endpoint.into(),
            ..Self::default()
        }
    }

    /// Set the client secret.
    pub fn client_secret(mut self, secret: impl Into<String>) -> Self {
        self.client_secret = Some(secret.into());
        self
    }

    /// Set the redirect URI.
    pub fn redirect_uri(mut self, uri: impl Into<String>) -> Self {
        self.redirect_uri = Some(uri.into());
        self
    }

    /// Set the authorization endpoint.
    pub fn authorize_endpoint(mut self, endpoint: impl Into<String>) -> Self {
        self.authorize_endpoint = Some(endpoint.into());
        self
    }

    /// Set the scopes requested by default.
    pub fn default_scopes(mut self, scopes: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.default_scopes = scopes.into_iter().map(Into::into).collect();
        self
    }
}

/// An access token, with its refresh token and expiry (unix seconds).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OAuthToken {
    /// Bearer token sent with requests.
    pub access_token: String,
    /// Refresh token, when issued.
    pub refresh_token: Option<String>,
    /// Expiry as unix seconds, when the server reports `expires_in`.
    pub expires_at: Option<u64>,
    /// Token type, usually `Bearer`.
    pub token_type: Option<String>,
}

impl OAuthToken {
    /// A token with no refresh token and no expiry.
    pub fn new(access_token: impl Into<String>) -> Self {
        Self {
            access_token: access_token.into(),
            refresh_token: None,
            expires_at: None,
            token_type: None,
        }
    }

    /// Set the refresh token.
    pub fn with_refresh_token(mut self, refresh_token: impl Into<String>) -> Self {
        self.refresh_token = Some(refresh_token.into());
        self
    }

    /// Set the expiry as unix seconds.
    pub fn expiring_at(mut self, unix_seconds: u64) -> Self {
        self.expires_at = Some(unix_seconds);
        self
    }

    /// Whether the token expires within `buffer` from now.
    pub fn is_expired_within(&self, buffer: Duration) -> bool {
        self.expires_at
            .is_some_and(|expires| now_secs().saturating_add(buffer.as_secs()) >= expires)
    }

    /// Parse a token response (`access_token`, `refresh_token`, `expires_in`, `token_type`).
    pub fn from_response(body: &Value) -> Result<Self> {
        let access_token = body
            .get("access_token")
            .and_then(Value::as_str)
            .ok_or_else(|| Error::OAuth("the token response has no access_token".to_owned()))?;

        Ok(Self {
            access_token: access_token.to_owned(),
            refresh_token: body.get("refresh_token").and_then(Value::as_str).map(str::to_owned),
            expires_at: body
                .get("expires_in")
                .and_then(Value::as_u64)
                .map(|seconds| now_secs() + seconds),
            token_type: body.get("token_type").and_then(Value::as_str).map(str::to_owned),
        })
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

/// The URL a user visits to grant access (authorization code grant).
pub fn authorization_url(config: &OAuthConfig, scopes: &[String], state: Option<&str>) -> Result<String> {
    let endpoint = config
        .authorize_endpoint
        .as_deref()
        .ok_or_else(|| Error::OAuth("no authorize endpoint is configured".to_owned()))?;
    let mut url = url::Url::parse(endpoint).map_err(|error| Error::OAuth(error.to_string()))?;
    let scopes = if scopes.is_empty() {
        &config.default_scopes
    } else {
        scopes
    };

    {
        let mut query = url.query_pairs_mut();
        query.append_pair("response_type", "code");
        query.append_pair("client_id", &config.client_id);
        if let Some(redirect) = &config.redirect_uri {
            query.append_pair("redirect_uri", redirect);
        }
        if !scopes.is_empty() {
            query.append_pair("scope", &scopes.join(" "));
        }
        if let Some(state) = state {
            query.append_pair("state", state);
        }
    }

    Ok(url.into())
}

/// Exchange an authorization code for a token.
pub async fn access_token_from_code(config: &OAuthConfig, code: &str) -> Result<OAuthToken> {
    let mut form = vec![
        ("grant_type".to_owned(), "authorization_code".to_owned()),
        ("code".to_owned(), code.to_owned()),
        ("client_id".to_owned(), config.client_id.clone()),
    ];
    if let Some(redirect) = &config.redirect_uri {
        form.push(("redirect_uri".to_owned(), redirect.clone()));
    }
    if let Some(secret) = &config.client_secret {
        form.push(("client_secret".to_owned(), secret.clone()));
    }
    request_token(&config.token_endpoint, form, None).await
}

/// Client credentials grant, sending the client ID and secret in the form body.
pub async fn client_credentials(config: &OAuthConfig, scopes: &[String]) -> Result<OAuthToken> {
    let mut form = vec![
        ("grant_type".to_owned(), "client_credentials".to_owned()),
        ("client_id".to_owned(), config.client_id.clone()),
    ];
    if let Some(secret) = &config.client_secret {
        form.push(("client_secret".to_owned(), secret.clone()));
    }
    push_scope(&mut form, config, scopes);
    request_token(&config.token_endpoint, form, None).await
}

/// Client credentials grant, sending the client ID and secret as HTTP basic auth.
pub async fn client_credentials_basic(config: &OAuthConfig, scopes: &[String]) -> Result<OAuthToken> {
    let secret = config
        .client_secret
        .clone()
        .ok_or_else(|| Error::OAuth("basic client credentials need a client secret".to_owned()))?;
    let mut form = vec![("grant_type".to_owned(), "client_credentials".to_owned())];
    push_scope(&mut form, config, scopes);
    request_token(&config.token_endpoint, form, Some((config.client_id.clone(), secret))).await
}

/// Exchange a refresh token for a new access token.
pub async fn refresh(config: &OAuthConfig, refresh_token: &str) -> Result<OAuthToken> {
    let mut form = vec![
        ("grant_type".to_owned(), "refresh_token".to_owned()),
        ("refresh_token".to_owned(), refresh_token.to_owned()),
        ("client_id".to_owned(), config.client_id.clone()),
    ];
    if let Some(secret) = &config.client_secret {
        form.push(("client_secret".to_owned(), secret.clone()));
    }
    request_token(&config.token_endpoint, form, None).await
}

fn push_scope(form: &mut Vec<(String, String)>, config: &OAuthConfig, scopes: &[String]) {
    let scopes = if scopes.is_empty() {
        &config.default_scopes
    } else {
        scopes
    };
    if !scopes.is_empty() {
        form.push(("scope".to_owned(), scopes.join(" ")));
    }
}

async fn request_token(
    endpoint: &str,
    form: Vec<(String, String)>,
    basic: Option<(String, String)>,
) -> Result<OAuthToken> {
    let mut pending = laravel::http::client::post(endpoint).accept_json().form(form);
    if let Some((user, password)) = basic {
        pending = pending.basic_auth(user, password);
    }

    let response = pending.send().await.map_err(|error| match error.response() {
        Some(response) => Error::OAuth(format!(
            "token endpoint returned {}: {}",
            response.status(),
            response.text()
        )),
        None => Error::OAuth(error.to_string()),
    })?;

    let body: Value = response.json().map_err(|error| Error::OAuth(error.to_string()))?;
    OAuthToken::from_response(&body)
}

type RefreshHook = Arc<dyn Fn(&OAuthToken) + Send + Sync>;

/// Holds an OAuth2 token for a connector, refreshing it before it expires.
#[derive(Clone)]
pub struct OAuthAuthenticator {
    config: Arc<OAuthConfig>,
    token: Arc<Mutex<OAuthToken>>,
    buffer: Duration,
    on_refresh: Option<RefreshHook>,
}

impl OAuthAuthenticator {
    /// Wrap a token. It is refreshed when it expires within 60 seconds.
    pub fn new(config: OAuthConfig, token: OAuthToken) -> Self {
        Self {
            config: Arc::new(config),
            token: Arc::new(Mutex::new(token)),
            buffer: Duration::from_secs(60),
            on_refresh: None,
        }
    }

    /// Change how early a token counts as expired.
    pub fn refresh_buffer(mut self, buffer: Duration) -> Self {
        self.buffer = buffer;
        self
    }

    /// Run `callback` with each refreshed token, so it can be persisted.
    pub fn on_refresh(mut self, callback: impl Fn(&OAuthToken) + Send + Sync + 'static) -> Self {
        self.on_refresh = Some(Arc::new(callback));
        self
    }

    /// A snapshot of the current token.
    pub fn token(&self) -> OAuthToken {
        self.token
            .lock()
            .map(|token| token.clone())
            .unwrap_or_else(|poisoned| poisoned.into_inner().clone())
    }

    /// The current access token.
    pub fn access_token(&self) -> String {
        self.token().access_token
    }

    /// Refresh the token if it has expired or is about to.
    pub async fn ensure_fresh(&self) -> Result<()> {
        let (expired, refresh_token) = {
            let token = self.token();
            (token.is_expired_within(self.buffer), token.refresh_token)
        };
        if !expired {
            return Ok(());
        }

        let refresh_token = refresh_token
            .ok_or_else(|| Error::OAuth("the access token has expired and there is no refresh token".to_owned()))?;

        let mut fresh = refresh(&self.config, &refresh_token).await?;
        if fresh.refresh_token.is_none() {
            fresh.refresh_token = Some(refresh_token);
        }

        if let Ok(mut token) = self.token.lock() {
            *token = fresh.clone();
        }
        if let Some(callback) = &self.on_refresh {
            callback(&fresh);
        }
        Ok(())
    }
}
