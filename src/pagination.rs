//! Pagination, the Saloon pagination plugin.
//!
//! [`Paginator`] walks every page of a list endpoint. How each page is requested and where its
//! items live is described by a [`PageRule`]. Three rules ship: [`PagedRule`] (`?page=n`),
//! [`OffsetRule`] (`?limit=..&offset=..`) and [`CursorRule`] (opaque cursor). Implement
//! [`PageRule`] for any other scheme.

use std::collections::VecDeque;

use laravel::stream::StreamExt;
use serde_json::Value;

use crate::connector::{Connector, dispatch};
use crate::error::{Error, Result};
use crate::request::{Request, WithQuery};
use crate::response::Response;

/// Number of identical bodies in a row that counts as an infinite loop.
const LOOP_WINDOW: usize = 5;

/// How one page is requested and read.
pub trait PageRule: Send + Sync {
    /// Query parameters for the page at zero-based `index`, given the cursor from the previous page.
    fn query_for_page(&self, index: u32, cursor: Option<&str>) -> Vec<(String, String)>;

    /// The items on a page.
    fn items(&self, response: &Response) -> Result<Vec<Value>>;

    /// Whether `response` is the final page. Defaults to an empty page.
    fn is_last_page(&self, response: &Response) -> bool {
        self.items(response).map(|items| items.is_empty()).unwrap_or(true)
    }

    /// The cursor for the next page, when the API uses cursors.
    fn next_cursor(&self, _response: &Response) -> Option<String> {
        None
    }

    /// The total number of pages, when the API reports it. Enables [`Paginator::concurrently`].
    fn total_pages(&self, _response: &Response) -> Option<u32> {
        None
    }
}

fn extract_items(response: &Response, key: Option<&str>) -> Result<Vec<Value>> {
    let value = match key {
        Some(key) => response.json_path(key)?.unwrap_or(Value::Null),
        None => response.json_value()?,
    };
    Ok(match value {
        Value::Array(items) => items,
        Value::Null => Vec::new(),
        other => vec![other],
    })
}

/// Pages numbered `?page=1`, `?page=2`, and so on (Saloon `PagedPaginator`).
#[derive(Debug, Clone)]
pub struct PagedRule {
    /// Query parameter that carries the page number.
    pub page_param: String,
    /// The first page number.
    pub start: u32,
    /// Dotted path of the items array, when it is not the whole body.
    pub items_key: Option<String>,
    /// Dotted path of the total page count, when the API reports it.
    pub total_pages_key: Option<String>,
}

impl Default for PagedRule {
    fn default() -> Self {
        Self {
            page_param: "page".to_owned(),
            start: 1,
            items_key: None,
            total_pages_key: None,
        }
    }
}

impl PageRule for PagedRule {
    fn query_for_page(&self, index: u32, _cursor: Option<&str>) -> Vec<(String, String)> {
        vec![(self.page_param.clone(), (self.start + index).to_string())]
    }

    fn items(&self, response: &Response) -> Result<Vec<Value>> {
        extract_items(response, self.items_key.as_deref())
    }

    fn total_pages(&self, response: &Response) -> Option<u32> {
        let key = self.total_pages_key.as_deref()?;
        response.json_path(key).ok()??.as_u64().map(|pages| pages as u32)
    }
}

/// Limit and offset pages (Saloon `LimitOffsetPaginator`).
#[derive(Debug, Clone)]
pub struct OffsetRule {
    /// Query parameter for the offset.
    pub offset_param: String,
    /// Query parameter for the page size.
    pub limit_param: String,
    /// Page size.
    pub limit: u32,
    /// Dotted path of the items array, when it is not the whole body.
    pub items_key: Option<String>,
}

impl OffsetRule {
    /// Offset pagination with the given page size and the conventional parameter names.
    pub fn new(limit: u32) -> Self {
        Self {
            offset_param: "offset".to_owned(),
            limit_param: "limit".to_owned(),
            limit,
            items_key: None,
        }
    }
}

impl PageRule for OffsetRule {
    fn query_for_page(&self, index: u32, _cursor: Option<&str>) -> Vec<(String, String)> {
        vec![
            (self.limit_param.clone(), self.limit.to_string()),
            (self.offset_param.clone(), (index * self.limit).to_string()),
        ]
    }

    fn items(&self, response: &Response) -> Result<Vec<Value>> {
        extract_items(response, self.items_key.as_deref())
    }

    fn is_last_page(&self, response: &Response) -> bool {
        self.items(response)
            .map(|items| (items.len() as u32) < self.limit)
            .unwrap_or(true)
    }
}

/// Cursor pagination, where each response names the next cursor (Saloon `CursorPaginator`).
#[derive(Debug, Clone)]
pub struct CursorRule {
    /// Query parameter that carries the cursor.
    pub cursor_param: String,
    /// Dotted path of the next cursor in the response body.
    pub next_cursor_key: String,
    /// Dotted path of the items array, when it is not the whole body.
    pub items_key: Option<String>,
}

impl CursorRule {
    /// Cursor pagination with the conventional `cursor` parameter.
    pub fn new(next_cursor_key: impl Into<String>) -> Self {
        Self {
            cursor_param: "cursor".to_owned(),
            next_cursor_key: next_cursor_key.into(),
            items_key: None,
        }
    }
}

impl PageRule for CursorRule {
    fn query_for_page(&self, _index: u32, cursor: Option<&str>) -> Vec<(String, String)> {
        cursor
            .map(|cursor| vec![(self.cursor_param.clone(), cursor.to_owned())])
            .unwrap_or_default()
    }

    fn items(&self, response: &Response) -> Result<Vec<Value>> {
        extract_items(response, self.items_key.as_deref())
    }

    fn next_cursor(&self, response: &Response) -> Option<String> {
        match response.json_path(&self.next_cursor_key).ok()?? {
            Value::String(cursor) if !cursor.is_empty() => Some(cursor),
            Value::Number(number) => Some(number.to_string()),
            _ => None,
        }
    }

    fn is_last_page(&self, response: &Response) -> bool {
        self.next_cursor(response).is_none()
    }
}

/// Walks the pages of a list endpoint. Nothing is sent until a page is requested.
pub struct Paginator<'a, C: Connector, R: Request + ?Sized> {
    connector: &'a C,
    request: &'a R,
    rule: Box<dyn PageRule>,
    index: u32,
    cursor: Option<String>,
    total: Option<u32>,
    done: bool,
    recent: VecDeque<Vec<u8>>,
    detect_infinite_loop: bool,
}

impl<'a, C: Connector, R: Request + ?Sized> Paginator<'a, C, R> {
    /// A paginator for `request` on `connector`, paged by `rule`.
    pub fn new(connector: &'a C, request: &'a R, rule: impl PageRule + 'static) -> Self {
        Self {
            connector,
            request,
            rule: Box::new(rule),
            index: 0,
            cursor: None,
            total: None,
            done: false,
            recent: VecDeque::new(),
            detect_infinite_loop: true,
        }
    }

    /// Turn the infinite loop guard on or off. It is on by default.
    pub fn detect_infinite_loop(mut self, detect: bool) -> Self {
        self.detect_infinite_loop = detect;
        self
    }

    /// The total number of pages, once the API has reported it.
    pub fn total_pages(&self) -> Option<u32> {
        self.total
    }

    /// Request the next page. `None` once the last page has been read.
    pub async fn next_page(&mut self) -> Result<Option<Response>> {
        if self.done {
            return Ok(None);
        }

        let extra = self.rule.query_for_page(self.index, self.cursor.as_deref());
        let wrapped = WithQuery {
            inner: self.request,
            extra,
        };
        let response = dispatch(self.connector, &wrapped).await?;

        self.index += 1;
        if self.total.is_none() {
            self.total = self.rule.total_pages(&response);
        }

        if self.detect_infinite_loop {
            self.recent.push_back(response.body().to_vec());
            if self.recent.len() > LOOP_WINDOW {
                self.recent.pop_front();
            }
            if self.recent.len() == LOOP_WINDOW && self.recent.iter().all(|body| *body == self.recent[0]) {
                return Err(Error::Pagination(
                    "Potential infinite loop detected! The last 5 requests have had exactly the same body.".to_owned(),
                ));
            }
        }

        let past_total = self.total.is_some_and(|total| self.index >= total);
        if past_total || self.rule.is_last_page(&response) {
            self.done = true;
        } else {
            self.cursor = self.rule.next_cursor(&response);
        }

        Ok(Some(response))
    }

    /// Every item across all remaining pages.
    pub async fn items(&mut self) -> Result<Vec<Value>> {
        let mut items = Vec::new();
        while let Some(response) = self.next_page().await? {
            items.extend(self.rule.items(&response)?);
        }
        Ok(items)
    }

    /// Every remaining page response.
    pub async fn responses(&mut self) -> Result<Vec<Response>> {
        let mut responses = Vec::new();
        while let Some(response) = self.next_page().await? {
            responses.push(response);
        }
        Ok(responses)
    }

    /// Fetch the first page, then the rest concurrently. Needs the API to report its page count
    /// through [`PageRule::total_pages`]. Returns all pages in order.
    pub async fn concurrently(&mut self, concurrency: usize) -> Result<Vec<Response>> {
        let mut responses = Vec::new();
        if let Some(first) = self.next_page().await? {
            responses.push(first);
        }

        let Some(total) = self.total else {
            return Err(Error::Pagination(
                "concurrent pagination needs the API to report its total pages".to_owned(),
            ));
        };

        let connector = self.connector;
        let request = self.request;
        let rule = &*self.rule;
        let start = self.index;
        let rest = laravel::stream::iter(start..total)
            .map(move |index| {
                let wrapped = WithQuery {
                    inner: request,
                    extra: rule.query_for_page(index, None),
                };
                async move { dispatch(connector, &wrapped).await }
            })
            .buffered(concurrency.max(1))
            .collect::<Vec<_>>()
            .await;

        for response in rest {
            responses.push(response?);
        }
        self.done = true;
        Ok(responses)
    }
}
