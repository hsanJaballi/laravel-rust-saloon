//! XML encoding and decoding, the Saloon XML wrangler plugin.
//!
//! XML is converted to and from JSON-shaped values: an object is an element with child elements,
//! repeated child names become arrays, and text-only elements become strings.

use quick_xml::Reader;
use quick_xml::events::Event;
use serde_json::{Map, Value};

use crate::error::{Error, Result};

/// Encode a value as an XML document with the given root element.
pub fn encode(root: &str, value: &Value) -> String {
    let mut out = String::new();
    write_element(&mut out, root, value);
    out
}

fn write_element(out: &mut String, name: &str, value: &Value) {
    match value {
        Value::Object(children) => {
            out.push('<');
            out.push_str(name);
            out.push('>');
            for (child, child_value) in children {
                write_element(out, child, child_value);
            }
            out.push_str("</");
            out.push_str(name);
            out.push('>');
        }
        Value::Array(items) => {
            for item in items {
                write_element(out, name, item);
            }
        }
        Value::Null => {
            out.push('<');
            out.push_str(name);
            out.push_str("/>");
        }
        scalar => {
            let text = match scalar {
                Value::String(text) => text.clone(),
                other => other.to_string(),
            };
            out.push('<');
            out.push_str(name);
            out.push('>');
            out.push_str(&escape(&text));
            out.push_str("</");
            out.push_str(name);
            out.push('>');
        }
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

struct Frame {
    name: String,
    children: Map<String, Value>,
    text: String,
}

impl Frame {
    fn new(name: String) -> Self {
        Self {
            name,
            children: Map::new(),
            text: String::new(),
        }
    }

    fn finish(self) -> (String, Value) {
        let value = if self.children.is_empty() {
            Value::String(self.text.trim().to_owned())
        } else {
            Value::Object(self.children)
        };
        (self.name, value)
    }
}

fn insert(children: &mut Map<String, Value>, name: String, value: Value) {
    match children.remove(&name) {
        None => {
            children.insert(name, value);
        }
        Some(Value::Array(mut items)) => {
            items.push(value);
            children.insert(name, Value::Array(items));
        }
        Some(existing) => {
            children.insert(name, Value::Array(vec![existing, value]));
        }
    }
}

/// Decode an XML document into an object keyed by its root element name.
pub fn decode(input: &str) -> Result<Value> {
    let mut reader = Reader::from_str(input);
    reader.config_mut().trim_text(false);

    let mut stack = vec![Frame::new(String::new())];

    loop {
        let event = reader.read_event().map_err(|error| Error::Decode(error.to_string()))?;
        match event {
            Event::Start(start) => {
                stack.push(Frame::new(String::from_utf8_lossy(start.name().as_ref()).into_owned()));
            }
            Event::Empty(empty) => {
                let frame = Frame::new(String::from_utf8_lossy(empty.name().as_ref()).into_owned());
                let (name, value) = frame.finish();
                if let Some(parent) = stack.last_mut() {
                    insert(&mut parent.children, name, value);
                }
            }
            Event::Text(text) => {
                let unescaped = text.xml_content().map_err(|error| Error::Decode(error.to_string()))?;
                if let Some(top) = stack.last_mut() {
                    top.text.push_str(&unescaped);
                }
            }
            Event::GeneralRef(reference) => {
                let raw = format!(
                    "&{};",
                    reference.decode().map_err(|error| Error::Decode(error.to_string()))?
                );
                let resolved = quick_xml::escape::unescape(&raw).map_err(|error| Error::Decode(error.to_string()))?;
                if let Some(top) = stack.last_mut() {
                    top.text.push_str(&resolved);
                }
            }
            Event::CData(data) => {
                if let Some(top) = stack.last_mut() {
                    top.text.push_str(&String::from_utf8_lossy(&data));
                }
            }
            Event::End(_) => {
                if stack.len() > 1 {
                    let frame = stack.pop().expect("a frame is open");
                    let (name, value) = frame.finish();
                    if let Some(parent) = stack.last_mut() {
                        insert(&mut parent.children, name, value);
                    }
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }

    let document = stack.pop().unwrap_or_else(|| Frame::new(String::new()));
    Ok(Value::Object(document.children))
}
