use crate::LogStore;
use crate::TerminalServer;
use crate::cli_ws::accept_client_exec_id;
use facepay_platform::testing::TestLogging;
use serde_json::Value;
use std::net::SocketAddr;
use std::time::Duration;
use tokio::io::AsyncReadExt as _;
use tokio::io::AsyncWriteExt as _;
use tokio::net::TcpStream;

const IO_TIMEOUT: Duration = Duration::from_secs(20);

const FRAME_MASK: [u8; 4] = [0x3a, 0x51, 0x07, 0xc4];

struct LiveConsole {
    address: SocketAddr,
    _temp: tempfile::TempDir,
}

impl LiveConsole {
    async fn start() -> Self {
        let temp = tempfile::tempdir().expect("tempdir");
        let store = LogStore::new(temp.path().to_path_buf(), true, 100);
        let router = TerminalServer::build_router(store);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind live console");
        let address = listener.local_addr().expect("live console address");

        tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });

        Self {
            address,
            _temp: temp,
        }
    }

    async fn connect(&self) -> TcpStream {
        TcpStream::connect(self.address)
            .await
            .expect("connect live console")
    }

    async fn session_cookie(&self) -> String {
        let mut stream = self.connect().await;
        let request = format!(
            "GET /api/v1/capabilities HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
            self.address
        );
        stream
            .write_all(request.as_bytes())
            .await
            .expect("send capabilities request");
        let head = read_head(&mut stream).await;

        head.lines()
            .find_map(|line| {
                line.strip_prefix("set-cookie: ")
                    .or_else(|| line.strip_prefix("Set-Cookie: "))
            })
            .and_then(|value| value.split(';').next())
            .expect("capabilities sets the CLI session cookie")
            .to_owned()
    }

    async fn upgrade(
        &self,
        origin: Option<&str>,
        cookie: Option<&str>,
    ) -> (TcpStream, String) {
        let mut stream = self.connect().await;
        let mut request = format!(
            "GET /ws/v1/cli HTTP/1.1\r\nHost: {}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\
             Sec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n",
            self.address
        );
        for (name, value) in [("Origin", origin), ("Cookie", cookie)] {
            if let Some(value) = value {
                request.push_str(name);
                request.push_str(": ");
                request.push_str(value);
                request.push_str("\r\n");
            }
        }
        request.push_str("\r\n");

        stream
            .write_all(request.as_bytes())
            .await
            .expect("send upgrade request");
        let head = read_head(&mut stream).await;

        (stream, head)
    }
}

async fn read_head(stream: &mut TcpStream) -> String {
    let mut head = Vec::new();
    let mut byte = [0_u8; 1];

    while !head.ends_with(b"\r\n\r\n") {
        tokio::time::timeout(IO_TIMEOUT, stream.read_exact(&mut byte))
            .await
            .expect("response head in time")
            .expect("read response head");
        head.push(byte[0]);
    }

    String::from_utf8(head).expect("ascii response head")
}

fn status_line(head: &str) -> &str {
    head.lines().next().unwrap_or_default()
}

fn client_text_frame(payload: &[u8]) -> Vec<u8> {
    let mut frame = vec![0x81];
    let length = u16::try_from(payload.len()).expect("test frame fits u16");

    if length < 126 {
        frame.push(0x80 | u8::try_from(length).expect("short frame length"));
    } else {
        frame.push(0x80 | 0x7e);
        frame.extend_from_slice(&length.to_be_bytes());
    }

    frame.extend_from_slice(&FRAME_MASK);
    frame.extend(
        payload
            .iter()
            .enumerate()
            .map(|(index, byte)| byte ^ FRAME_MASK[index % 4]),
    );
    frame
}

async fn read_server_json(stream: &mut TcpStream) -> Value {
    loop {
        let mut header = [0_u8; 2];
        tokio::time::timeout(IO_TIMEOUT, stream.read_exact(&mut header))
            .await
            .expect("frame in time")
            .expect("read frame header");
        let opcode = header[0] & 0x0f;
        let length = match header[1] & 0x7f {
            126 => {
                let mut extended = [0_u8; 2];
                stream.read_exact(&mut extended).await.expect("u16 length");
                usize::from(u16::from_be_bytes(extended))
            }
            127 => {
                let mut extended = [0_u8; 8];
                stream.read_exact(&mut extended).await.expect("u64 length");
                usize::try_from(u64::from_be_bytes(extended)).expect("frame length fits usize")
            }
            short => usize::from(short),
        };
        let mut payload = vec![0_u8; length];
        stream
            .read_exact(&mut payload)
            .await
            .expect("frame payload");

        if opcode == 0x1 {
            return serde_json::from_slice(&payload).expect("server sends JSON text frames");
        }
    }
}

#[test]
fn client_exec_ids_are_kept_only_when_short_and_safe() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    assert_eq!(
        accept_client_exec_id(Some("exec-1732650000-1")),
        "exec-1732650000-1"
    );
    assert_eq!(accept_client_exec_id(Some("a.b_c-9")), "a.b_c-9");

    for rejected in [
        None,
        Some(""),
        Some("has space"),
        Some("quote\"inject"),
        Some("<script>"),
    ] {
        let generated = accept_client_exec_id(rejected);
        assert_eq!(generated.len(), 36, "{rejected:?} must get a server UUID");
    }

    let too_long = "x".repeat(65);
    assert_ne!(accept_client_exec_id(Some(&too_long)), too_long);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cli_upgrade_requires_loopback_origin_and_the_session_cookie() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let console = LiveConsole::start().await;
    let cookie = console.session_cookie().await;
    let origin = format!("http://{}", console.address);

    let (_, no_cookie) = console.upgrade(Some(&origin), None).await;
    assert!(status_line(&no_cookie).contains("403"), "{no_cookie}");

    let (_, no_origin) = console.upgrade(None, Some(&cookie)).await;
    assert!(status_line(&no_origin).contains("403"), "{no_origin}");

    let (_, cross_site) = console
        .upgrade(Some("https://evil.example"), Some(&cookie))
        .await;
    assert!(status_line(&cross_site).contains("403"), "{cross_site}");

    let last = if cookie.ends_with('0') { '1' } else { '0' };
    let forged = format!("{}{last}", &cookie[..cookie.len() - 1]);
    assert_ne!(forged, cookie);
    let (_, wrong_token) = console.upgrade(Some(&origin), Some(&forged)).await;
    assert!(status_line(&wrong_token).contains("403"), "{wrong_token}");

    let (_, accepted) = console.upgrade(Some(&origin), Some(&cookie)).await;
    assert!(status_line(&accepted).contains("101"), "{accepted}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn every_reply_carries_the_browser_exec_id_and_errors_fail_closed() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let console = LiveConsole::start().await;
    let cookie = console.session_cookie().await;
    let origin = format!("http://localhost:{}", console.address.port());
    let (mut stream, head) = console.upgrade(Some(&origin), Some(&cookie)).await;
    assert!(status_line(&head).contains("101"), "{head}");

    let exec = serde_json::json!({
        "type": "exec",
        "execId": "exec-test-7",
        "line": "no-such-group list",
    });
    stream
        .write_all(&client_text_frame(exec.to_string().as_bytes()))
        .await
        .expect("send exec frame");

    let started = read_server_json(&mut stream).await;
    assert_eq!(started["type"], "started");
    assert_eq!(started["execId"], "exec-test-7");

    let exit = loop {
        let message = read_server_json(&mut stream).await;
        assert_eq!(message["execId"], "exec-test-7", "{message}");
        if message["type"] == "exit" {
            break message;
        }
    };

    assert_ne!(exit["code"], 0, "an unknown command must never succeed");
    assert!(exit["error"].is_string());
}
