//! Port of Saloon's `Body/*Test.php`: JSON, form, multipart, string, XML and stream bodies.
mod common;

use std::io::Write;

use http::Method;
use laravel::Application;
use laravel_saloon::prelude::*;
use laravel_saloon::{FilePart, FileSource, MockClient, MockResponse};
use serde_json::json;

struct Api;
impl Connector for Api {
    fn base_url(&self) -> String {
        "https://api.example.com".to_owned()
    }
}

struct Send {
    method: Method,
    body: Body,
}
impl Request for Send {
    fn method(&self) -> Method {
        self.method.clone()
    }
    fn endpoint(&self) -> String {
        "submit".to_owned()
    }
    fn body(&self) -> Option<Body> {
        Some(self.body.clone())
    }
}

#[laravel::test(app = common::create)]
async fn json_body_is_sent_as_json(_app: Application) {
    let mock = MockClient::new()
        .add("api.example.com/submit", MockResponse::status(200))
        .activate();
    Api.send(&Send {
        method: Method::POST,
        body: Body::json(json!({ "name": "Taylor" })),
    })
    .await
    .unwrap();

    mock.assert_sent(|request| request.json::<serde_json::Value>().unwrap()["name"] == "Taylor");
}

#[laravel::test(app = common::create)]
async fn form_body_is_url_encoded(_app: Application) {
    let mock = MockClient::new()
        .add("api.example.com/submit", MockResponse::status(200))
        .activate();
    Api.send(&Send {
        method: Method::POST,
        body: Body::form([("name", "Sara"), ("role", "Consultant")]),
    })
    .await
    .unwrap();

    mock.assert_sent(|request| {
        request.header("content-type") == Some("application/x-www-form-urlencoded")
            && String::from_utf8_lossy(request.body()).contains("name=Sara")
    });
}

#[laravel::test(app = common::create)]
async fn text_body_keeps_content_type(_app: Application) {
    let mock = MockClient::new()
        .add("api.example.com/submit", MockResponse::status(200))
        .activate();
    Api.send(&Send {
        method: Method::PUT,
        body: Body::text("Remember the milk."),
    })
    .await
    .unwrap();

    mock.assert_sent(|request| {
        request.header("content-type") == Some("text/plain") && request.body() == b"Remember the milk."
    });
}

#[laravel::test(app = common::create)]
async fn xml_body_is_encoded_from_a_value(_app: Application) {
    let mock = MockClient::new()
        .add("api.example.com/submit", MockResponse::status(200))
        .activate();
    Api.send(&Send {
        method: Method::POST,
        body: Body::xml("order", &json!({ "id": 7, "item": "Lone Star" })),
    })
    .await
    .unwrap();

    mock.assert_sent(|request| {
        request.header("content-type") == Some("application/xml")
            && request.body() == b"<order><id>7</id><item>Lone Star</item></order>"
    });
}

#[laravel::test(app = common::create)]
async fn multipart_body_sends_fields_and_files(_app: Application) {
    let file = tempfile_path("multipart");
    std::fs::write(&file, b"hello").unwrap();
    let file_name = file.file_name().unwrap().to_string_lossy().into_owned();

    let mock = MockClient::new()
        .add("api.example.com/submit", MockResponse::status(200))
        .activate();
    Api.send(&Send {
        method: Method::POST,
        body: Body::Multipart {
            fields: vec![("quarter".into(), "Q3".into())],
            files: vec![
                FilePart {
                    name: "report".into(),
                    source: FileSource::Path(file.clone()),
                },
                FilePart {
                    name: "avatar".into(),
                    source: FileSource::Data {
                        file_name: "avatar.png".into(),
                        bytes: vec![1, 2, 3],
                    },
                },
            ],
        },
    })
    .await
    .unwrap();

    mock.assert_sent(|request| {
        request
            .header("content-type")
            .is_some_and(|value| value.starts_with("multipart/form-data"))
            && request.has_file("report", &file_name)
            && request.has_file("avatar", "avatar.png")
    });
    let _ = std::fs::remove_file(file);
}

#[laravel::test(app = common::create)]
async fn stream_body_streams_a_file(_app: Application) {
    let file = tempfile_path("stream");
    std::fs::File::create(&file).unwrap().write_all(b"streamed").unwrap();

    let mock = MockClient::new()
        .add("api.example.com/submit", MockResponse::status(200))
        .activate();
    Api.send(&Send {
        method: Method::PUT,
        body: Body::File {
            content_type: "application/zip".into(),
            path: file.clone(),
        },
    })
    .await
    .unwrap();

    mock.assert_sent(|request| request.body() == b"streamed");
    let _ = std::fs::remove_file(file);
}

fn tempfile_path(stem: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("laravel-saloon-{stem}-{}", std::process::id()))
}
