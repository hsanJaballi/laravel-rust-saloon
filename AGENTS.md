# AGENTS.md

Crate: `laravel-saloon` (library, edition 2024, Rust 1.99). Depends on `laravel-rust` 0.1.

## Commands

- `cargo test` — all suites
- `cargo clippy --all-targets` — must be warning-free
- `cargo fmt` — before committing

## Rules

- Every outgoing request goes through `laravel::http::client`. Never add a private `reqwest::Client`,
  or `client::fake()` stops intercepting it.
- Tests use `#[laravel::test(app = common::create)]` and `MockClient`. Keep the `HttpFake` handle alive.
- Port Saloon behaviour, not PHP structure. Each module doc names the Saloon class it mirrors.
