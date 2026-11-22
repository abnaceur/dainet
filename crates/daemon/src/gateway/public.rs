//! Loopback bearer-authenticated public work. Quoting does not authorize a
//! payment. Only an exact explicit approval enters the durable requester queue.
use super::{authorized, error, App};
use axum::{
    body::Bytes,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde::Deserialize;

fn reply(value: anyhow::Result<serde_json::Value>) -> Response {
    match value {
        Ok(value) => Json(value).into_response(),
        Err(_) => error(
            StatusCode::BAD_REQUEST,
            "public_request_unavailable_or_invalid",
        ),
    }
}
fn intent(value: &str) -> anyhow::Result<Vec<u8>> {
    anyhow::ensure!(
        value.len() == 64
            && value
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
        "invalid intent"
    );
    Ok(hex::decode(value)?)
}
pub(super) async fn quote(State(app): State<App>, headers: HeaderMap, bytes: Bytes) -> Response {
    if !authorized(&headers, &app) {
        return error(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    reply(crate::public_quotes::prepare(&app.engine, &bytes).await)
}
pub(super) async fn approve(State(app): State<App>, headers: HeaderMap, bytes: Bytes) -> Response {
    if !authorized(&headers, &app) {
        return error(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    reply(crate::public_quotes::submit(&app.engine, &bytes).await)
}
pub(super) async fn list(State(app): State<App>, headers: HeaderMap) -> Response {
    if !authorized(&headers, &app) {
        return error(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    if app.engine.config.mode == "private" {
        return error(StatusCode::BAD_REQUEST, "public_requests_unavailable");
    }
    reply(crate::public_requester::list(&app.engine))
}
pub(super) async fn status(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    if !authorized(&headers, &app) {
        return error(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    reply(intent(&id).and_then(|key| crate::public_requester::status(&app.engine, &key)))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Cancel {
    accept: bool,
}
pub(super) async fn cancel(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<String>,
    bytes: Bytes,
) -> Response {
    if !authorized(&headers, &app) {
        return error(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    reply((|| {
        let request: Cancel = serde_json::from_slice(&bytes)?;
        anyhow::ensure!(request.accept, "explicit cancellation required");
        crate::public_requester::cancel(&app.engine, &intent(&id)?)
    })())
}
