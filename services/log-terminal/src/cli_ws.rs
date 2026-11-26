//! WebSocket domain CLI bridge (`GET /ws/v1/cli`) and schema endpoint (`GET /api/v1/cli/schema`).
//!
//! Protects WebSocket upgrades against Cross-Site WebSocket Hijacking (CSWSH) via a mandatory
//! loopback `Origin` and the per-process session cookie (`cli_session`), limits each session to one
//! active command of at most 4 KiB, and executes `facepay-admin` in-process via [`AdminEngine`]
//! without ever spawning an OS shell.

use axum::extract::ws::Message;
use axum::extract::ws::WebSocket;
use axum::http::HeaderMap;
use axum::http::header;
use facepay_admin::engine::AdminEngine;
use facepay_admin::engine::MAX_COMMAND_LINE_BYTES;
use facepay_admin::error::AdminCliError;
use facepay_admin::safety::ConfirmPrompt;
use facepay_admin::safety::MutationPlan;
use facepay_platform::loopback::is_loopback_host;
use serde::Deserialize;
use serde::Serialize;
use std::io::Write;
use std::sync::Arc;
use std::sync::mpsc as std_mpsc;
use std::time::Duration;
use std::time::Instant;
use tokio::sync::mpsc;
use uuid::Uuid;

const PROMPT_TIMEOUT_SECS: u64 = 30;

const WS_EVENT_BUFFER: usize = 64;

const EXIT_OK: i32 = 0;

const EXIT_OPERATIONAL_ERROR: i32 = 1;

const EXIT_USAGE_ERROR: i32 = 2;

const MAX_EXEC_ID_BYTES: usize = 64;

/// Largest WebSocket message or frame a CLI session accepts (a command line plus JSON framing).
pub const MAX_WS_MESSAGE_BYTES: usize = 16 * 1024;

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum ClientMessage {
    Exec {
        #[serde(default, rename = "execId")]
        exec_id: Option<String>,
        line: String,
        #[serde(default, rename = "dryRun")]
        dry_run: bool,
    },
    Confirm {
        #[serde(rename = "execId")]
        exec_id: String,
        token: String,
        answer: String,
    },
    Cancel {
        #[serde(rename = "execId")]
        exec_id: String,
    },
}

#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum ServerMessage {
    Started {
        #[serde(rename = "execId")]
        exec_id: String,
        line: String,
        #[serde(rename = "dryRun")]
        dry_run: bool,
    },
    Chunk {
        #[serde(rename = "execId")]
        exec_id: String,
        stream: &'static str,
        data: String,
    },
    Prompt {
        #[serde(rename = "execId")]
        exec_id: String,
        token: String,
        kind: &'static str,
        #[serde(rename = "expectedPrefix")]
        expected_prefix: String,
        target: String,
        action: String,
        reason: String,
        irreversible: bool,
        #[serde(rename = "timeoutSecs")]
        timeout_secs: u64,
        message: String,
    },
    Exit {
        #[serde(rename = "execId")]
        exec_id: String,
        code: i32,
        #[serde(rename = "durationMs")]
        duration_ms: u64,
        error: Option<String>,
    },
}

enum PromptReply {
    Answer(String),
    Cancel,
}

struct PendingPrompt {
    exec_id: String,
    token: String,
    reply_tx: std_mpsc::SyncSender<PromptReply>,
}

enum WorkerEvent {
    Send(ServerMessage),
    RegisterPrompt {
        pending: PendingPrompt,
        prompt_msg: ServerMessage,
    },
    Finished {
        exit_msg: ServerMessage,
    },
}

struct WsStdoutWriter {
    exec_id: String,
    tx: mpsc::Sender<WorkerEvent>,
}

impl Write for WsStdoutWriter {
    fn write(
        &mut self,
        buf: &[u8],
    ) -> std::io::Result<usize> {
        let text = String::from_utf8_lossy(buf).into_owned();

        if !text.is_empty() {
            let _ = self
                .tx
                .blocking_send(WorkerEvent::Send(ServerMessage::Chunk {
                    exec_id: self.exec_id.clone(),
                    stream: "stdout",
                    data: text,
                }));
        }

        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

struct WsConfirmPrompt {
    exec_id: String,
    tx: mpsc::Sender<WorkerEvent>,
}

impl ConfirmPrompt for WsConfirmPrompt {
    fn confirm(
        &mut self,
        plan: &MutationPlan,
    ) -> Result<bool, AdminCliError> {
        let token = Uuid::new_v4().to_string();
        let expected_prefix = plan.confirmation_token();
        let kind = if plan.irreversible {
            "short_target"
        } else {
            "confirm"
        };
        let message = format!(
            "Confirm {} on {} (reason: {}). Type '{}' within {}s.",
            plan.action, plan.target, plan.reason, expected_prefix, PROMPT_TIMEOUT_SECS
        );
        let (reply_tx, reply_rx) = std_mpsc::sync_channel(1);
        let pending = PendingPrompt {
            exec_id: self.exec_id.clone(),
            token: token.clone(),
            reply_tx,
        };
        let prompt_msg = ServerMessage::Prompt {
            exec_id: self.exec_id.clone(),
            token,
            kind,
            expected_prefix: expected_prefix.clone(),
            target: plan.target.clone(),
            action: plan.action.clone(),
            reason: plan.reason.as_str().to_owned(),
            irreversible: plan.irreversible,
            timeout_secs: PROMPT_TIMEOUT_SECS,
            message,
        };

        if self
            .tx
            .blocking_send(WorkerEvent::RegisterPrompt {
                pending,
                prompt_msg,
            })
            .is_err()
        {
            return Ok(false);
        }

        match reply_rx.recv_timeout(Duration::from_secs(PROMPT_TIMEOUT_SECS)) {
            Ok(PromptReply::Answer(answer)) => Ok(answer.trim() == expected_prefix),
            Ok(PromptReply::Cancel)
            | Err(std_mpsc::RecvTimeoutError::Timeout | std_mpsc::RecvTimeoutError::Disconnected) => {
                Ok(false)
            }
        }
    }
}

struct SessionState {
    active_exec_id: Option<String>,
    pending_prompt: Option<PendingPrompt>,
    worker_rx: Option<mpsc::Receiver<WorkerEvent>>,
}

/// Handles a single authenticated loopback WebSocket session for `facepay-admin`.
#[tracing::instrument(skip_all, name = "cli_ws_session")]
pub async fn handle_cli_socket(
    mut socket: WebSocket,
    engine: Arc<AdminEngine>,
) {
    let mut session = SessionState {
        active_exec_id: None,
        pending_prompt: None,
        worker_rx: None,
    };

    loop {
        tokio::select! {
            incoming = socket.recv() => {
                match incoming {
                    Some(Ok(Message::Text(text))) => {
                        if !handle_client_text(&mut socket, &engine, &text, &mut session).await {
                            break;
                        }
                    }
                    Some(Ok(Message::Ping(payload))) => {
                        if socket.send(Message::Pong(payload)).await.is_err() {
                            break;
                        }
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Ok(_)) => {}
                    Some(Err(error)) => {
                        tracing::debug!(%error, "cli websocket receive error");
                        break;
                    }
                }
            }
            event = recv_worker_event(&mut session.worker_rx) => {
                let Some(event) = event else {
                    session.worker_rx = None;
                    session.pending_prompt = None;
                    let Some(exec_id) = session.active_exec_id.take() else {
                        continue;
                    };
                    tracing::error!(%exec_id, "cli command worker stopped without an exit message");
                    let exit_msg = ServerMessage::Exit {
                        exec_id,
                        code: EXIT_OPERATIONAL_ERROR,
                        duration_ms: 0,
                        error: Some("command worker stopped unexpectedly".to_owned()),
                    };
                    if !send_json(&mut socket, &exit_msg).await {
                        break;
                    }
                    continue;
                };

                match event {
                    WorkerEvent::Send(msg) => {
                        if !send_json(&mut socket, &msg).await {
                            break;
                        }
                    }
                    WorkerEvent::RegisterPrompt { pending, prompt_msg } => {
                        session.pending_prompt = Some(pending);
                        if !send_json(&mut socket, &prompt_msg).await {
                            break;
                        }
                    }
                    WorkerEvent::Finished { exit_msg } => {
                        session.active_exec_id = None;
                        session.pending_prompt = None;
                        session.worker_rx = None;
                        if !send_json(&mut socket, &exit_msg).await {
                            break;
                        }
                    }
                }
            }
        }
    }

    if let Some(pending) = session.pending_prompt.take() {
        let _ = pending.reply_tx.try_send(PromptReply::Cancel);
    }
}

async fn recv_worker_event(rx: &mut Option<mpsc::Receiver<WorkerEvent>>) -> Option<WorkerEvent> {
    match rx {
        Some(receiver) => receiver.recv().await,
        None => std::future::pending().await,
    }
}

async fn handle_client_text(
    socket: &mut WebSocket,
    engine: &Arc<AdminEngine>,
    raw: &str,
    session: &mut SessionState,
) -> bool {
    let parsed: ClientMessage = match serde_json::from_str(raw) {
        Ok(msg) => msg,
        Err(error) => {
            let msg = ServerMessage::Exit {
                exec_id: Uuid::new_v4().to_string(),
                code: EXIT_USAGE_ERROR,
                duration_ms: 0,
                error: Some(format!("invalid websocket message: {error}")),
            };
            return send_json(socket, &msg).await;
        }
    };

    match parsed {
        ClientMessage::Exec {
            exec_id,
            line,
            dry_run,
        } => {
            let request = ExecRequest {
                exec_id: accept_client_exec_id(exec_id.as_deref()),
                line,
                dry_run,
            };
            start_exec(socket, engine, session, request).await
        }
        ClientMessage::Confirm {
            exec_id,
            token,
            answer,
        } => {
            if let Some(pending) = session.pending_prompt.as_ref()
                && pending.exec_id == exec_id
                && pending.token == token
                && let Some(owned) = session.pending_prompt.take()
            {
                let _ = owned.reply_tx.try_send(PromptReply::Answer(answer));
            }
            true
        }
        ClientMessage::Cancel { exec_id } => {
            if let Some(pending) = session.pending_prompt.as_ref()
                && pending.exec_id == exec_id
                && let Some(owned) = session.pending_prompt.take()
            {
                let _ = owned.reply_tx.try_send(PromptReply::Cancel);
            }
            true
        }
    }
}

struct ExecRequest {
    exec_id: String,
    line: String,
    dry_run: bool,
}

async fn start_exec(
    socket: &mut WebSocket,
    engine: &Arc<AdminEngine>,
    session: &mut SessionState,
    request: ExecRequest,
) -> bool {
    let ExecRequest {
        exec_id,
        line,
        dry_run,
    } = request;

    if session.active_exec_id.is_some() {
        let msg = ServerMessage::Exit {
            exec_id,
            code: EXIT_USAGE_ERROR,
            duration_ms: 0,
            error: Some("another command is already running in this session".to_owned()),
        };
        return send_json(socket, &msg).await;
    }

    if line.len() > MAX_COMMAND_LINE_BYTES {
        let msg = ServerMessage::Exit {
            exec_id,
            code: EXIT_USAGE_ERROR,
            duration_ms: 0,
            error: Some(format!(
                "command line exceeds maximum length of {MAX_COMMAND_LINE_BYTES} bytes"
            )),
        };
        return send_json(socket, &msg).await;
    }

    let started_msg = ServerMessage::Started {
        exec_id: exec_id.clone(),
        line: line.clone(),
        dry_run,
    };

    if !send_json(socket, &started_msg).await {
        return false;
    }

    let (tx, rx) = mpsc::channel(WS_EVENT_BUFFER);
    session.active_exec_id = Some(exec_id.clone());
    session.worker_rx = Some(rx);

    let engine_clone = Arc::clone(engine);
    tokio::task::spawn_blocking(move || {
        run_blocking_command(&engine_clone, exec_id, &line, dry_run, &tx);
    });

    true
}

/// Keeps the browser's own execution id when it is a short token of `[A-Za-z0-9._-]`, so every
/// reply can be matched to the command block that sent it; anything else gets a server UUID.
pub(crate) fn accept_client_exec_id(raw: Option<&str>) -> String {
    match raw {
        Some(id)
            if !id.is_empty()
                && id.len() <= MAX_EXEC_ID_BYTES
                && id.bytes().all(|byte| {
                    byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-')
                }) =>
        {
            id.to_owned()
        }
        _ => Uuid::new_v4().to_string(),
    }
}

#[tracing::instrument(skip_all, fields(exec_id = %exec_id, dry_run))]
fn run_blocking_command(
    engine: &AdminEngine,
    exec_id: String,
    line: &str,
    dry_run: bool,
    tx: &mpsc::Sender<WorkerEvent>,
) {
    let started = Instant::now();
    let mut stdout = WsStdoutWriter {
        exec_id: exec_id.clone(),
        tx: tx.clone(),
    };
    let mut prompt = WsConfirmPrompt {
        exec_id: exec_id.clone(),
        tx: tx.clone(),
    };

    let result = engine.execute_line(line, dry_run, &mut prompt, &mut stdout);
    let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);

    let exit_msg = match result {
        Ok(()) => ServerMessage::Exit {
            exec_id,
            code: EXIT_OK,
            duration_ms,
            error: None,
        },
        Err(error) => {
            let error_text = error.to_string();
            let _ = tx.blocking_send(WorkerEvent::Send(ServerMessage::Chunk {
                exec_id: exec_id.clone(),
                stream: "stderr",
                data: format!("error: {error_text}\n"),
            }));

            ServerMessage::Exit {
                exec_id,
                code: error_exit_code(&error),
                duration_ms,
                error: Some(error_text),
            }
        }
    };

    if let ServerMessage::Exit { code, .. } = &exit_msg {
        tracing::info!(code, duration_ms, "domain cli command finished");
    }

    let _ = tx.blocking_send(WorkerEvent::Finished { exit_msg });
}

fn error_exit_code(error: &AdminCliError) -> i32 {
    match error {
        AdminCliError::Config(_) | AdminCliError::Validation(_) | AdminCliError::Cancelled => {
            EXIT_USAGE_ERROR
        }
        AdminCliError::Tls(_)
        | AdminCliError::Api { .. }
        | AdminCliError::Transport(_)
        | AdminCliError::HealthCheckFailed { .. }
        | AdminCliError::DocsDrift { .. }
        | AdminCliError::Io { .. } => EXIT_OPERATIONAL_ERROR,
    }
}

async fn send_json(
    socket: &mut WebSocket,
    msg: &ServerMessage,
) -> bool {
    let Ok(text) = serde_json::to_string(msg) else {
        return false;
    };

    socket.send(Message::Text(text.into())).await.is_ok()
}

/// Validates that an `Origin` header, when present, refers strictly to a loopback host (prevents
/// cross-origin CSRF on body-less POSTs).
pub(crate) fn is_allowed_loopback_origin(headers: &HeaderMap) -> bool {
    headers.get(header::ORIGIN).is_none() || is_present_loopback_origin(headers)
}

/// Requires an `Origin` header naming a loopback host. Browsers always send it on WebSocket
/// upgrades, so its absence means a non-browser client (prevents Cross-Site WebSocket Hijacking).
pub(crate) fn is_present_loopback_origin(headers: &HeaderMap) -> bool {
    let Some(Ok(origin)) = headers.get(header::ORIGIN).map(|value| value.to_str()) else {
        return false;
    };

    let Some(rest) = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"))
    else {
        return false;
    };

    let authority = rest.trim_end_matches('/');
    !authority.contains('/') && is_loopback_host(authority)
}
