//! Shared test application: the framework's HTTP client is registered, as applications do.

use laravel::Application;
use laravel::http::client::Client;

/// Application factory for `#[laravel::test(app = create)]`.
pub fn create() -> Application {
    Application::configure()
        .with_services(|app| {
            app.instance(Client::new());
        })
        .create()
}
