//! `POST /import`: a file dropped on the canvas or chosen with Import… (research R-07).

use crate::assets::{ImportResult, MAX_IMPORT_BYTES, too_large};
use crate::ws::{ConnectionGate, Event};
use axum::Json;
use axum::body::Bytes;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use std::sync::Arc;
use tokio::sync::oneshot;

#[derive(Deserialize)]
pub struct ImportQuery {
    secret: Option<String>,
    name: Option<String>,
}

/// The largest body axum reads; bigger uploads get 413 before reaching the handler.
pub const BODY_LIMIT: usize = MAX_IMPORT_BYTES + 1;

pub async fn upload(
    headers: HeaderMap,
    Query(query): Query<ImportQuery>,
    State(gate): State<Arc<ConnectionGate>>,
    body: Bytes,
) -> Response {
    let authorized = query
        .secret
        .as_deref()
        .is_some_and(|s| crate::ws::secrets_match(s, &gate.secret));
    if !authorized {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let origin = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok());
    if origin != Some(gate.origin.as_str()) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if body.len() > MAX_IMPORT_BYTES {
        let refused = ImportResult::Refused { error: too_large() };
        return (StatusCode::PAYLOAD_TOO_LARGE, Json(refused)).into_response();
    }
    let name = query.name.unwrap_or_else(|| "image".to_string());
    let (reply, answer) = oneshot::channel();
    let event = Event::Import {
        name,
        bytes: body.to_vec(),
        reply,
    };
    if gate.events.send(event).is_err() {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    match answer.await {
        Ok(result) => Json(result).into_response(),
        Err(_) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}
