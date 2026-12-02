//! Port of Saloon's `XmlWrangler` tests: encoding, decoding, nested and repeated elements.
mod common;

use laravel::Application;
use laravel_saloon::prelude::*;
use laravel_saloon::xml;
use laravel_saloon::{MockClient, MockResponse};
use serde_json::json;

#[test]
fn encodes_nested_objects_and_arrays() {
    let encoded = xml::encode(
        "order",
        &json!({ "id": 7, "tags": ["a", "b"], "customer": { "name": "Sara & Co" } }),
    );
    assert_eq!(
        encoded,
        "<order><id>7</id><tags>a</tags><tags>b</tags><customer><name>Sara &amp; Co</name></customer></order>"
    );
}

#[test]
fn decodes_elements_text_and_repeated_children() {
    let value = xml::decode("<orders><order>1</order><order>2</order><meta><count>2</count></meta></orders>").unwrap();
    assert_eq!(value["orders"]["order"], json!(["1", "2"]));
    assert_eq!(value["orders"]["meta"]["count"], "2");
}

#[test]
fn decode_unescapes_entities_and_cdata() {
    let value = xml::decode("<note><text>a &amp; b</text><raw><![CDATA[<kept>]]></raw></note>").unwrap();
    assert_eq!(value["note"]["text"], "a & b");
    assert_eq!(value["note"]["raw"], "<kept>");
}

#[test]
fn round_trip_preserves_structure() {
    let original = json!({ "item": { "sku": "X-1", "qty": "3" } });
    let encoded = xml::encode("order", &original);
    let decoded = xml::decode(&encoded).unwrap();
    assert_eq!(decoded["order"]["item"]["sku"], "X-1");
}

#[laravel::test(app = common::create)]
async fn response_xml_is_decoded(_app: Application) {
    let _mock = MockClient::new()
        .add(
            "api.example.com/feed",
            MockResponse::text("<feed><title>Lone Star</title></feed>"),
        )
        .activate();

    struct Api;
    impl Connector for Api {
        fn base_url(&self) -> String {
            "https://api.example.com".to_owned()
        }
    }
    struct Feed;
    impl Request for Feed {
        fn method(&self) -> http::Method {
            http::Method::GET
        }
        fn endpoint(&self) -> String {
            "feed".to_owned()
        }
    }

    let response = Api.send(&Feed).await.unwrap();
    assert_eq!(response.xml().unwrap()["feed"]["title"], "Lone Star");
}
