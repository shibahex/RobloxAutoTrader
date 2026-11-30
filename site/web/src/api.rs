//! Talking to the local server. Same structs as the server (the `shared`
//! crate), so a mismatch is a compile error.

use gloo_net::http::{Method, RequestBuilder, Response};
use serde::{de::DeserializeOwned, Serialize};
use shared::{ApiError, CHANGE_HEADER};

fn fail(message: impl ToString) -> ApiError {
    ApiError { message: message.to_string(), section: None, key: None }
}

async fn read<T: DeserializeOwned>(response: Response) -> Result<T, ApiError> {
    let ok = response.ok();
    let status = response.status();
    let text = response.text().await.map_err(fail)?;
    if ok {
        return serde_json::from_str(&text).map_err(fail);
    }
    Err(serde_json::from_str::<ApiError>(&text).unwrap_or_else(|_| {
        if text.trim().is_empty() {
            fail(format!("The server answered {status}."))
        } else {
            fail(text)
        }
    }))
}

fn offline(e: gloo_net::Error) -> ApiError {
    fail(format!("Can't reach tradebot-site. Is its window still open? ({e})"))
}

pub async fn get<T: DeserializeOwned>(url: &str) -> Result<T, ApiError> {
    let response = RequestBuilder::new(url).send().await.map_err(offline)?;
    read(response).await
}

/// A request that changes something: it carries the x-tradebot header the
/// server asks for.
pub async fn send<T: DeserializeOwned>(
    method: Method,
    url: &str,
    body: Option<&impl Serialize>,
) -> Result<T, ApiError> {
    let builder = RequestBuilder::new(url).method(method).header(CHANGE_HEADER, "1");
    let request = match body {
        Some(body) => builder.json(body).map_err(fail)?,
        None => builder.build().map_err(fail)?,
    };
    let response = request.send().await.map_err(offline)?;
    read(response).await
}

/// No body (toggle, delete).
pub const NOTHING: Option<&()> = None;
