//! Request bodies: Saloon's JSON, form, multipart, string, XML and stream bodies.

use std::path::PathBuf;

use serde::Serialize;
use serde_json::Value;

use laravel::http::client::{Attachment, PendingRequest};

/// Where a multipart file comes from.
#[derive(Debug, Clone)]
pub enum FileSource {
    /// Stream a file from disk.
    Path(PathBuf),
    /// Send in-memory bytes under a filename.
    Data { file_name: String, bytes: Vec<u8> },
}

/// A file attached to a multipart body.
#[derive(Debug, Clone)]
pub struct FilePart {
    /// Multipart field name.
    pub name: String,
    /// Content source.
    pub source: FileSource,
}

/// A request body.
#[derive(Debug, Clone)]
pub enum Body {
    /// `application/json`.
    Json(Value),
    /// `application/x-www-form-urlencoded`.
    Form(Vec<(String, String)>),
    /// `multipart/form-data` with text fields and files.
    Multipart {
        /// Text fields.
        fields: Vec<(String, String)>,
        /// Files.
        files: Vec<FilePart>,
    },
    /// Raw bytes with an explicit content type (string, XML, or any other format).
    Raw {
        /// Content type header value.
        content_type: String,
        /// The body bytes.
        bytes: Vec<u8>,
    },
    /// Stream a file from disk.
    File {
        /// Content type header value.
        content_type: String,
        /// The file to stream.
        path: PathBuf,
    },
}

impl Body {
    /// A JSON body from any serializable value.
    pub fn json(value: impl Serialize) -> Self {
        Self::Json(serde_json::to_value(value).unwrap_or(Value::Null))
    }

    /// A URL-encoded form body.
    pub fn form<K: Into<String>, V: Into<String>>(pairs: impl IntoIterator<Item = (K, V)>) -> Self {
        Self::Form(pairs.into_iter().map(|(k, v)| (k.into(), v.into())).collect())
    }

    /// A plain-text body.
    pub fn text(content: impl Into<String>) -> Self {
        Self::Raw {
            content_type: "text/plain".to_owned(),
            bytes: content.into().into_bytes(),
        }
    }

    /// An XML body, encoded from a JSON-shaped value with the given root element.
    pub fn xml(root: &str, value: &Value) -> Self {
        Self::Raw {
            content_type: "application/xml".to_owned(),
            bytes: crate::xml::encode(root, value).into_bytes(),
        }
    }

    /// Raw bytes with a content type.
    pub fn raw(content_type: impl Into<String>, bytes: impl Into<Vec<u8>>) -> Self {
        Self::Raw {
            content_type: content_type.into(),
            bytes: bytes.into(),
        }
    }

    pub(crate) fn apply(&self, pending: PendingRequest) -> PendingRequest {
        match self {
            Self::Json(value) => pending.json(value),
            Self::Form(pairs) => pending.form(pairs),
            Self::Multipart { fields, files } => {
                let mut pending = pending.form(fields);
                for file in files {
                    let attachment = match &file.source {
                        FileSource::Path(path) => Attachment::from_path(path),
                        FileSource::Data { file_name, bytes } => {
                            Attachment::from_data(bytes.clone(), file_name.clone())
                        }
                    };
                    pending = pending.attach(&file.name, attachment);
                }
                pending
            }
            Self::Raw { content_type, bytes } => pending.body(bytes.clone(), content_type),
            Self::File { content_type, path } => pending.body_file(path, content_type),
        }
    }
}
