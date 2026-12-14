//! Claude haha's client WebSocket, never Claude Code's plugin or model API.
use super::*;
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    net::{Ipv4Addr, SocketAddrV4, TcpStream},
    sync::OnceLock,
};
use tungstenite::{Message, WebSocket};

fn endpoints() -> &'static Mutex<BTreeMap<String, u16>> {
    static ENDPOINTS: OnceLock<Mutex<BTreeMap<String, u16>>> = OnceLock::new();
    ENDPOINTS.get_or_init(Mutex::default)
}

fn port(endpoint: &str) -> Option<u16> {
    let url = reqwest::Url::parse(endpoint).ok()?;
    (url.scheme() == "http"
        && url.host_str() == Some("127.0.0.1")
        && url.username().is_empty()
        && url.password().is_none()
        && url.path() == "/"
        && url.query().is_none()
        && url.fragment().is_none())
    .then(|| url.port_or_known_default())
    .flatten()
    .filter(|port| *port != 0)
}

/// Only the relay's inherited client environment supplies this address.
pub fn register(session: &str, endpoint: &str) {
    if valid_uuid(session) {
        if let Some(port) = port(endpoint) {
            endpoints()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(session.into(), port);
        }
    }
}

pub fn registered(session: &str) -> bool {
    endpoints()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .contains_key(session)
}

fn pending() -> &'static Mutex<BTreeMap<String, String>> {
    static PENDING: OnceLock<Mutex<BTreeMap<String, String>>> = OnceLock::new();
    PENDING.get_or_init(Mutex::default)
}

pub(super) fn waiting(request: &str) -> bool {
    pending()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .values()
        .any(|id| id == request)
}

fn read(socket: &mut WebSocket<TcpStream>) -> Result<Value> {
    loop {
        match socket.read().map_err(|_| Failure::AcceptanceUncertain)? {
            Message::Text(text) => {
                return serde_json::from_str(&text)
                    .map_err(|_| Failure::Protocol("Invalid Claude haha event".into()))
            }
            Message::Ping(bytes) => {
                let _ = socket.send(Message::Pong(bytes));
            }
            Message::Close(_) => return Err(Failure::AcceptanceUncertain),
            _ => {}
        }
    }
}

pub(super) fn deliver(
    request: &SendRequest,
    receipt: &Receipt,
    timeout: Duration,
    file: &std::path::Path,
    gate: Arc<Mutex<()>>,
) -> Result<Receipt> {
    if pending()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .contains_key(&request.session_id)
    {
        return Err(Failure::Unavailable("A message already waits for this Claude haha session; wait for its delivery before sending another".into()));
    }
    if request.model.is_some()
        || !matches!(request.operation, Operation::Automatic | Operation::Enqueue)
    {
        return Err(Failure::Unsupported(
            "Claude haha accepts labelled messages without model or permission changes".into(),
        ));
    }
    let port = *endpoints().lock().unwrap_or_else(|e| e.into_inner())
        .get(&request.session_id).ok_or_else(|| Failure::Unavailable(
            "Open this Claude haha session and call a HUD message tool once to register its local channel".into()))?;
    let address = SocketAddrV4::new(Ipv4Addr::LOCALHOST, port);
    let stream = TcpStream::connect_timeout(&address.into(), timeout)
        .map_err(|_| Failure::Unavailable("Claude haha local server is not running".into()))?;
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))?;
    let url = format!("ws://127.0.0.1:{port}/ws/{}", request.session_id);
    let (mut socket, _) = tungstenite::client(url.as_str(), stream)
        .map_err(|_| Failure::Unavailable("Claude haha refused the local connection; no message sent (authentication may be required)".into()))?;
    let deadline = std::time::Instant::now() + timeout;
    // Wait for the host's admission snapshot, not a guess from transcript activity.
    loop {
        if std::time::Instant::now() >= deadline {
            return Err(Failure::TimedOut);
        }
        let event = read(&mut socket)?;
        if event["type"] == "permission_requests_snapshot" {
            if event["turnActive"] != false {
                let mut queued = receipt.clone();
                queued.state = DeliveryState::Queued;
                queued.reason = Some(
                    "Waiting in Agent HUD for Claude haha to become idle; keep HUD running".into(),
                );
                let request = request.clone();
                let receipt = receipt.clone();
                let file = file.to_path_buf();
                pending()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(request.session_id.clone(), request.request_id.clone());
                std::thread::spawn(move || {
                    let _ = socket
                        .get_mut()
                        .set_read_timeout(Some(Duration::from_secs(3600)));
                    let end = std::time::Instant::now() + Duration::from_secs(3600);
                    let outcome = (|| {
                        loop {
                            if std::time::Instant::now() >= end {
                                return Err(Failure::TimedOut);
                            }
                            let event = read(&mut socket).map_err(|_| {
                                Failure::Unavailable(
                                    "Claude haha disconnected before queued delivery".into(),
                                )
                            })?;
                            if event["type"] == "status" && event["state"] == "idle" {
                                break;
                            }
                            if event["type"] == "session_state" && event["turnState"] == "idle" {
                                break;
                            }
                        }
                        socket.get_mut().set_read_timeout(Some(timeout))?;
                        submit(socket, &request, &receipt, timeout)
                    })();
                    // The sending owner writes the queued attempt before this
                    // worker may replace it with its acknowledgement.
                    let _guard = gate.lock().unwrap_or_else(|e| e.into_inner());
                    if let Ok(Some(mut attempt)) = super::journal::read_attempt(&file) {
                        match outcome {
                            Ok(receipt) => attempt.receipt = receipt,
                            Err(error) => {
                                attempt.receipt.state = if error == Failure::AcceptanceUncertain {
                                    DeliveryState::Uncertain
                                } else {
                                    DeliveryState::Failed
                                };
                                attempt.receipt.reason = Some(error.to_string());
                            }
                        }
                        attempt.settled = true;
                        let _ = super::journal::write_attempt(&file, &attempt, false);
                    }
                    pending()
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .remove(&request.session_id);
                });
                return Ok(queued);
            }
            break;
        }
    }
    submit(socket, request, receipt, timeout)
}

fn submit(
    mut socket: WebSocket<TcpStream>,
    request: &SendRequest,
    receipt: &Receipt,
    timeout: Duration,
) -> Result<Receipt> {
    let deadline = std::time::Instant::now() + timeout;
    let text = &request.text;
    socket
        .send(Message::Text(
            json!({"type":"user_message", "content":text})
                .to_string()
                .into(),
        ))
        .map_err(|_| Failure::AcceptanceUncertain)?;
    loop {
        if std::time::Instant::now() >= deadline {
            return Err(Failure::AcceptanceUncertain);
        }
        let event = read(&mut socket)?;
        if event["type"] == "error" {
            return Err(Failure::AcceptanceUncertain);
        }
        if event["type"] == "user_message_replay"
            && event["content"].as_str() == Some(text.as_str())
        {
            let mut result = receipt.clone();
            result.state = DeliveryState::Taken;
            result.reason = None;
            // Keeping an observer attached prevents the host disconnect cleanup
            // from cancelling a turn when the desktop tab was closed meanwhile.
            std::thread::spawn(move || {
                let _ = socket
                    .get_mut()
                    .set_read_timeout(Some(Duration::from_secs(3600)));
                let end = std::time::Instant::now() + Duration::from_secs(3600);
                while std::time::Instant::now() < end {
                    match read(&mut socket) {
                        Ok(event) if event["type"] == "status" && event["state"] == "idle" => break,
                        Ok(_) => {}
                        Err(_) => break,
                    }
                }
                let _ = socket.close(None);
            });
            return Ok(result);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    #[test]
    fn cc_haha_endpoint_is_only_an_explicit_loopback_origin() {
        assert_eq!(port("http://127.0.0.1:7140"), Some(7140));
        for endpoint in [
            "https://127.0.0.1:7140",
            "http://example.com",
            "http://127.0.0.1:0",
            "http://user@127.0.0.1",
            "http://127.0.0.1/path",
            "http://127.0.0.1?token=secret",
        ] {
            assert_eq!(port(endpoint), None, "{endpoint}");
        }
    }

    fn exchange(busy: bool, acknowledge: bool) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let endpoint = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        let session = uuid::Uuid::new_v4().to_string();
        register(&session, &endpoint);
        let fixture = tempfile::tempdir().unwrap();
        let paths = LocalClientPaths {
            claude_channel: fixture.path().join("claude"),
            codex_data: fixture.path().join("codex"),
            receipts: fixture.path().join("receipts"),
        };
        let clients = LocalClients::new(
            paths,
            vec![SessionTarget {
                provider: Provider::CcHaha,
                session_id: session.clone(),
                thread_id: None,
                parent_id: None,
            }],
        )
        .unwrap();
        let request = SendRequest {
            provider: Provider::CcHaha,
            session_id: session.clone(),
            request_id: uuid::Uuid::new_v4().to_string(),
            text: "[Agent HUD fixture] no model is called".into(),
            form: PromptForm::Labelled,
            operation: Operation::Enqueue,
            expected_turn_id: None,
            model: None,
            reasoning_effort: None,
            permission: None,
            images: Vec::new(),
        };
        let expected = request.text.clone();
        let (release, idle) = std::sync::mpsc::channel();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut socket = tungstenite::accept(stream).unwrap();
            socket
                .send(Message::Text(
                    json!({"type":"permission_requests_snapshot", "turnActive":busy})
                        .to_string()
                        .into(),
                ))
                .unwrap();
            if busy {
                idle.recv_timeout(Duration::from_secs(5)).unwrap();
                socket
                    .send(Message::Text(
                        json!({"type":"status", "state":"idle"}).to_string().into(),
                    ))
                    .unwrap();
            }
            let message = read(&mut socket).unwrap();
            assert_eq!(message, json!({"type":"user_message", "content":expected}));
            if !acknowledge {
                let _ = socket.close(None);
                return;
            }
            socket
                .send(Message::Text(
                    json!({"type":"user_message_replay", "content":expected})
                        .to_string()
                        .into(),
                ))
                .unwrap();
            socket
                .send(Message::Text(
                    json!({"type":"status", "state":"idle"}).to_string().into(),
                ))
                .unwrap();
            // No second prompt is allowed on this connection.
            while let Ok(message) = socket.read() {
                assert!(!matches!(message, Message::Text(_)));
            }
        });
        let receipt = clients.send(request.clone()).unwrap();
        let expected_state = if acknowledge {
            DeliveryState::Taken
        } else {
            DeliveryState::Uncertain
        };
        assert_eq!(
            receipt.state,
            if busy {
                DeliveryState::Queued
            } else {
                expected_state
            }
        );
        if busy {
            release.send(()).unwrap();
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            loop {
                let receipt = clients
                    .receipt(Provider::CcHaha, &session, &request.request_id)
                    .unwrap()
                    .unwrap();
                if receipt.state == DeliveryState::Taken {
                    break;
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "queued message was not acknowledged: {receipt:?}"
                );
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        assert_eq!(clients.send(request).unwrap().state, expected_state);
        server.join().unwrap();
    }

    #[test]
    fn cc_haha_idle_delivery_needs_exact_replay_and_deduplicates() {
        exchange(false, true);
    }

    #[test]
    fn cc_haha_busy_delivery_waits_for_idle_and_deduplicates() {
        exchange(true, true);
    }

    #[test]
    fn cc_haha_uncertain_acceptance_is_never_retried() {
        exchange(false, false);
    }
}
