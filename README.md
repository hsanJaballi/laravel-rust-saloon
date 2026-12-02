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

Register the application's HTTP client once, in `with_services`:

```rust
Application::configure().with_services(|app| {
    app.instance(laravel::http::client::Client::new());
})
```

## Coverage

| Saloon feature | Module |
| --- | --- |
| Connector, request, response, DTO requests, solo requests | `connector`, `request`, `response`, `request::SoloRequest` |
| JSON, form, multipart, text, XML, stream bodies | `body`, `xml` |
| Token, basic, header, query, multi authenticators | `auth` |
| OAuth2: authorization code, client credentials (form and basic), refresh | `oauth2` |
| Config, retries, delay, timeouts, accept JSON, API version, throw on errors | `config`, `connector` |
| Request and response middleware | `middleware` |
| Pools with bounded concurrency | `pool` |
| Pagination plugin: paged, limit/offset, cursor, custom rules, infinite loop guard, concurrent | `pagination` |
| Caching plugin | `cache` |
| Rate-limit plugin | `rate_limit` |
| XML wrangler | `xml` |
| Lawman architecture checks | `lawman` |
| MockClient, MockResponse, sequences, fixtures, recording | `mock` |

Not included: Saloon's auto SDK generator (a code generator, not a runtime library), digest and
certificate authenticators, and the PHP-specific Laravel plugin.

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

Mock patterns match from their start to the end of the URL. A pattern without a trailing `*`
matches as a prefix, so `api.example.com/songs` also matches `...songs?page=2`.

## License

MIT
