# laravel-saloon

Saloon for Laravel Rust. Build API integrations and SDKs as reusable connectors and requests,
ported from [Saloon](https://github.com/saloonphp/saloon) v4 and its plugins.

Requests are sent through the framework's `laravel::http::client`, so retries, timeouts, client
hooks and `client::fake()` all apply.

```rust
use http::Method;
use laravel_saloon::prelude::*;

struct GitHub;
impl Connector for GitHub {
    fn base_url(&self) -> String {
        "https://api.github.com".to_owned()
    }
}

struct GetUser(String);
impl Request for GetUser {
    fn method(&self) -> Method {
        Method::GET
    }
    fn endpoint(&self) -> String {
        format!("users/{}", self.0)
    }
}

let response = GitHub.send(&GetUser("taylor".into())).await?;
```

Sending needs an application context, so call it from a handler, job, or `#[laravel::test]`.

Register the application's HTTP client once, in `with_services`:

```rust
Application::configure().with_services(|app| {
    app.instance(laravel::http::client::Client::new());
})
```

## Status

This is an early release (0.x). Each area below is marked by how far it matches Saloon and how
well it is tested.

| Area | Module | Status |
| --- | --- | --- |
| Connectors, requests, responses, DTO requests, solo requests | `connector`, `request`, `response` | Implemented, tested |
| JSON, form, multipart, text, raw, file-stream bodies | `body` | Implemented, tested |
| Token, basic, header, query, multi authenticators | `auth` | Implemented, tested |
| OAuth2: authorization code, client credentials (form and basic), refresh | `oauth2` | Implemented. Refresh-on-expiry is tested, but the authorization code and client credentials flows are tested only against mocks, not a live server |
| Config: retries, delay, timeouts, accept JSON, API version, throw on errors | `config`, `connector` | Implemented, tested |
| Request and response middleware | `middleware` | Implemented. Only the response hook used by recording is tested directly |
| Pools with bounded concurrency | `pool` | Implemented, lightly tested. Saloon's async promise API has no direct equivalent |
| Pagination: paged, limit/offset, cursor, custom rules, loop guard, concurrent fetch | `pagination` | Implemented, tested. `Paginator` is not a Rust `Iterator`; pages are fetched with `next_page()` |
| Caching: in-memory `ArrayCache` and `LaravelCache` | `cache` | `ArrayCache` tested. `LaravelCache` is not covered by tests |
| Rate limiting: sliding-window buckets | `rate_limit` | Implemented, tested. Saloon's rate-limit plugin has more features (response-header driven limits) that are not ported |
| XML: encode and decode to JSON-shaped values | `xml` | Implemented, tested. Saloon's XML wrangler query API (XPath-style) is not ported |
| Lawman architecture checks | `lawman` | Partial. Four checks (HTTPS base URL, base URL equality, required header, authenticator presence) plus method, endpoint and body checks on requests. Not the full Lawman expectation set |
| Mocking: `MockClient`, `MockResponse`, sequences, fixtures, recording | `mock` | Implemented, tested. Built on `client::fake()` |

Not ported:

- Saloon's auto SDK generator (a code generator, not a runtime library).
- Digest and certificate authenticators.
- The PHP-specific Laravel plugin and Laravel-only helpers.

The test suite is a port of the main behaviours from Saloon's `tests/Feature` directory. It is not a
one-to-one port of every Saloon test.

## Testing

```rust
#[laravel::test(app = create)]
async fn lists_songs(_app: Application) {
    let mock = MockClient::new()
        .add("api.example.com/songs", MockResponse::json(serde_json::json!([])))
        .activate();
    // ...
    mock.assert_sent_count(1);
}
```

Mock patterns are matched against the full request URL, and `*` is a wildcard. `MockClient` adds a
trailing `*` to patterns that lack one, so `api.example.com/songs` also matches
`api.example.com/songs?page=2`. The framework's own `client::fake().with(..)` does not do this.

## License

MIT
