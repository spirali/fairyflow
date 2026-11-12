//! The websocket, the only route that carries project data.

use crate::console::ConsoleReply;
use crate::protocol::{ClientMessage, ServerMessage};
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use std::sync::Arc;
use tokio::sync::mpsc;

pub enum Outgoing {
    Text(String),
    Frame(Vec<u8>),
}

pub enum Event {
    Connected {
        connection: u64,
        sender: mpsc::UnboundedSender<Outgoing>,
    },
    Disconnected {
        connection: u64,
    },
    Client {
        connection: u64,
        message: ClientMessage,
    },
    Rendered(Vec<u8>),
    FilesChanged(Vec<std::path::PathBuf>),
    /// Image files in use changed on disk.
    ImagesChanged(Vec<std::path::PathBuf>),
    /// Changed image files have been read.
    ImagesLoaded(Vec<crate::image_reload::Loaded>),
    /// A program the editor started has exited.
    EditorExited,
    Console(ConsoleReply),
    Thumbnail(Box<ServerMessage>),
    /// A file uploaded with `POST /import`, answered on `reply`.
    Import {
        name: String,
        bytes: Vec<u8>,
        reply: tokio::sync::oneshot::Sender<crate::assets::ImportResult>,
    },
}

pub struct ConnectionGate {
    pub secret: String,
    pub origin: String,
    pub events: mpsc::UnboundedSender<Event>,
    pub next_connection: std::sync::atomic::AtomicU64,
}

#[derive(Deserialize)]
pub struct SecretQuery {
    secret: Option<String>,
}

/// Compares without stopping at the first difference.
pub(crate) fn secrets_match(given: &str, expected: &str) -> bool {
    let (a, b) = (given.as_bytes(), expected.as_bytes());
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

pub async fn upgrade(
    upgrade: WebSocketUpgrade,
    headers: HeaderMap,
    Query(query): Query<SecretQuery>,
    State(gate): State<Arc<ConnectionGate>>,
) -> Response {
    let authorized = query
        .secret
        .as_deref()
        .is_some_and(|s| secrets_match(s, &gate.secret));
    if !authorized {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let origin = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok());
    if origin != Some(gate.origin.as_str()) {
        return StatusCode::FORBIDDEN.into_response();
    }
    upgrade
        .max_message_size(1024 * 1024)
        .on_upgrade(move |socket| run_connection(socket, gate))
        .into_response()
}

async fn run_connection(mut socket: WebSocket, gate: Arc<ConnectionGate>) {
    let connection = gate
        .next_connection
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let (sender, mut outgoing) = mpsc::unbounded_channel();
    if gate
        .events
        .send(Event::Connected { connection, sender })
        .is_err()
    {
        return;
    }
    loop {
        tokio::select! {
            next = outgoing.recv() => {
                let Some(next) = next else { break };
                let message = match next {
                    Outgoing::Text(text) => Message::Text(text.into()),
                    Outgoing::Frame(bytes) => Message::Binary(bytes.into()),
                };
                if socket.send(message).await.is_err() {
                    break;
                }
            }
            received = socket.recv() => {
                match received {
                    Some(Ok(Message::Text(text))) => {
                        match serde_json::from_str::<ClientMessage>(&text) {
                            Ok(message) => {
                                let event = Event::Client { connection, message };
                                if gate.events.send(event).is_err() {
                                    break;
                                }
                            }
                            Err(error) => tracing::warn!("ignoring malformed message: {error}"),
                        }
                    }
                    Some(Ok(_)) => {}
                    _ => break,
                }
            }
        }
    }
    let _ = gate.events.send(Event::Disconnected { connection });
}

pub fn encode(message: &ServerMessage) -> Outgoing {
    Outgoing::Text(serde_json::to_string(message).expect("messages always serialize"))
}
