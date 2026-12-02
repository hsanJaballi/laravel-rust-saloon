//! Saloon authenticators: token, basic, header, query, multi, and OAuth2.

use laravel::http::client::PendingRequest;

use crate::error::Result;
use crate::oauth2::OAuthAuthenticator;

/// How a request is authenticated.
#[derive(Clone)]
pub enum Authenticator {
    /// `Authorization: Bearer <token>` (Saloon `TokenAuthenticator`).
    Token(String),
    /// `Authorization: Basic ...` (Saloon `BasicAuthenticator`).
    Basic {
        /// Username.
        username: String,
        /// Password.
        password: String,
    },
    /// A custom header (Saloon `HeaderAuthenticator`).
    Header {
        /// Header name.
        name: String,
        /// Header value.
        value: String,
    },
    /// A query parameter (Saloon `QueryAuthenticator`).
    Query {
        /// Parameter name.
        name: String,
        /// Parameter value.
        value: String,
    },
    /// Several authenticators applied in order (Saloon `MultiAuthenticator`).
    Multi(Vec<Authenticator>),
    /// OAuth2 access token with refresh (Saloon `OAuthAuthenticator`).
    OAuth(OAuthAuthenticator),
}

impl std::fmt::Debug for Authenticator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Token(_) => f.write_str("Token(<redacted>)"),
            Self::Basic { username, .. } => f.debug_struct("Basic").field("username", username).finish(),
            Self::Header { name, .. } => f.debug_struct("Header").field("name", name).finish(),
            Self::Query { name, .. } => f.debug_struct("Query").field("name", name).finish(),
            Self::Multi(items) => f.debug_tuple("Multi").field(&items.len()).finish(),
            Self::OAuth(_) => f.write_str("OAuth(..)"),
        }
    }
}

impl Authenticator {
    /// Refresh anything that must be current before sending (OAuth2 tokens).
    pub(crate) fn prepare<'a>(
        &'a self,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<()>> + Send + 'a>> {
        Box::pin(async move {
            match self {
                Self::Multi(items) => {
                    for item in items {
                        item.prepare().await?;
                    }
                    Ok(())
                }
                Self::OAuth(oauth) => oauth.ensure_fresh().await,
                _ => Ok(()),
            }
        })
    }

    /// Attach the credentials to the pending request.
    pub(crate) fn apply(&self, pending: PendingRequest) -> PendingRequest {
        match self {
            Self::Token(token) => pending.token(token),
            Self::Basic { username, password } => pending.basic_auth(username, password),
            Self::Header { name, value } => pending.header(name, value),
            Self::Query { name, value } => pending.query(vec![(name.clone(), value.clone())]),
            Self::Multi(items) => items.iter().fold(pending, |pending, item| item.apply(pending)),
            Self::OAuth(oauth) => pending.token(oauth.access_token()),
        }
    }
}
