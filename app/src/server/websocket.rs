//! ExoMotion's optional persistent JSON-RPC-over-WebSocket transport.
//! TLS terminates at the private Cloudflare tunnel. This is an explicitly
//! documented ExoMotion transport, not the standard MCP Streamable HTTP API.
use super::*;
use std::io::{self, Cursor};
use std::net::{Shutdown, ToSocketAddrs};
use std::time::{Duration, Instant};
use tungstenite::{
    handshake::client::Request,
    protocol::{frame::coding::CloseCode, CloseFrame, WebSocketConfig},
    Error, Message,
};

const LIMIT: usize = 1024 * 1024;
const REPLY_LIMIT: usize = 8 * 1024 * 1024;
const MAX_CLIENTS: usize = 8;
const IDLE: Duration = Duration::from_secs(300);
const IO_TIMEOUT: Duration = Duration::from_secs(1);
const WRITE_TIMEOUT: Duration = Duration::from_secs(6);

fn config() -> WebSocketConfig {
    WebSocketConfig::default()
        .read_buffer_size(16 * 1024)
        .write_buffer_size(0)
        .max_write_buffer_size(REPLY_LIMIT + 128)
        .max_message_size(Some(LIMIT))
        .max_frame_size(Some(LIMIT))
}

pub(super) fn is_upgrade(headers: &str) -> bool {
    let has = |key: &str, wanted: &str| {
        headers
            .lines()
            .filter_map(|line| line.split_once(':'))
            .any(|(k, v)| {
                k.eq_ignore_ascii_case(key)
                    && v.split(',')
                        .any(|value| value.trim().eq_ignore_ascii_case(wanted))
            })
    };
    has("upgrade", "websocket")
        && has("connection", "upgrade")
        && !headers.lines().any(|line| {
            line.split_once(':')
                .is_some_and(|(k, _)| k.eq_ignore_ascii_case("transfer-encoding"))
        })
}

// The HTTP router has already read the bounded header to enforce local host,
// origin and private-link policy. Replay precisely those bytes to Tungstenite
// (including any already-read bytes) before continuing on the socket.
struct Prefixed {
    header: Cursor<Vec<u8>>,
    stream: TcpStream,
}
impl Read for Prefixed {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        let n = self.header.read(bytes)?;
        if n == 0 {
            self.stream.read(bytes)
        } else {
            Ok(n)
        }
    }
}
impl Write for Prefixed {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.stream.write(bytes)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}

#[derive(Default)]
pub(super) struct Pool {
    stop: Arc<AtomicBool>,
    workers: Vec<JoinHandle<()>>,
}
impl Pool {
    pub(super) fn with_shutdown(stop: Arc<AtomicBool>) -> Self {
        Self {
            stop,
            workers: Vec::new(),
        }
    }
    pub(super) fn start(
        &mut self,
        mut stream: TcpStream,
        header: Vec<u8>,
        port: u16,
        remote: bool,
    ) -> io::Result<()> {
        self.workers.retain(|handle| !handle.is_finished());
        if self.workers.len() >= MAX_CLIENTS {
            return respond(
                &mut stream,
                "503 Service Unavailable",
                "text/plain",
                b"WebSocket connection limit reached; close an existing connection",
            );
        }
        let stop = self.stop.clone();
        let worker = thread::Builder::new()
            .name("MCP WebSocket".into())
            .stack_size(2 * 1024 * 1024)
            .spawn(move || {
                // Do not put private link paths or tool input into logs.
                let _ = serve(stream, header, port, remote, &stop);
            })?;
        self.workers.push(worker);
        Ok(())
    }
}
impl Drop for Pool {
    fn drop(&mut self) {
        // Closing the listener/tunnel revokes established WS sessions too.
        // Only in-flight tool calls may finish; idle sockets wake in one second.
        self.stop.store(true, Ordering::Release);
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
    }
}

fn close(socket: &mut tungstenite::WebSocket<Prefixed>, code: CloseCode, reason: &'static str) {
    let _ = socket.close(Some(CloseFrame {
        code,
        reason: reason.into(),
    }));
    let _ = socket.get_ref().stream.shutdown(Shutdown::Both);
}

fn limited_json(value: &Value) -> io::Result<Vec<u8>> {
    struct Bounded(Vec<u8>);
    impl Write for Bounded {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if bytes.len() > REPLY_LIMIT.saturating_sub(self.0.len()) {
                return Err(io::Error::other("WebSocket response limit exceeded"));
            }
            self.0.extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let mut writer = Bounded(Vec::new());
    serde_json::to_writer(&mut writer, value)?;
    Ok(writer.0)
}

fn send(socket: &mut tungstenite::WebSocket<Prefixed>, value: &Value) -> Result<(), Error> {
    let data = limited_json(value).unwrap_or_else(|_| {
        // The mutation itself may already be committed. Tell the client to
        // inspect it before repeating the request, or use chunked transfers.
        json!({"jsonrpc":"2.0","id":value["id"],"error":{"code":-32000,
            "message":"Response exceeds 8 MiB. Check current project before retrying an edit; use chunked media or export tools."}}).to_string().into_bytes()
    });
    let text = String::from_utf8(data).expect("JSON is UTF-8");
    socket.send(Message::Text(text.into()))
}

fn rpc_error(code: i32, message: &'static str) -> Value {
    json!({"jsonrpc":"2.0","id":null,"error":{"code":code,"message":message}})
}

fn progress_token(request: &Value) -> Option<Value> {
    if request["method"] != "tools/call" || request.get("id").is_none() {
        return None;
    }
    let v = request.pointer("/params/_meta/progressToken")?;
    (v.is_i64() || v.is_u64() || v.as_str().is_some_and(|s| s.len() <= 256)).then(|| v.clone())
}
fn progress(token: &Value, value: u32, message: &'static str) -> Value {
    json!({"jsonrpc":"2.0","method":"notifications/progress","params":{"progressToken":token,"progress":value,"total":1,"message":message}})
}

fn serve(
    stream: TcpStream,
    header: Vec<u8>,
    port: u16,
    remote: bool,
    stop: &AtomicBool,
) -> Result<(), Error> {
    stream.set_read_timeout(Some(IO_TIMEOUT))?;
    stream.set_write_timeout(Some(WRITE_TIMEOUT))?;
    let mut socket = tungstenite::accept_with_config(
        Prefixed {
            header: Cursor::new(header),
            stream,
        },
        Some(config()),
    )
    .map_err(|_| Error::Io(io::Error::other("WebSocket upgrade failed")))?;
    struct CursorSession(Option<String>,bool);
    impl Drop for CursorSession{fn drop(&mut self){if let Some(key)=&self.0{presence::remove(key,self.1);}}}
    let mut cursor=CursorSession(None,remote);
    let mut activity = Instant::now();
    loop {
        if stop.load(Ordering::Acquire) {
            close(&mut socket, CloseCode::Away, "MCP access stopped");
            break;
        }
        if activity.elapsed() >= IDLE {
            close(&mut socket, CloseCode::Away, "Idle connection expired");
            break;
        }
        match socket.read() {
            Ok(Message::Text(text)) => {
                // A tunnel stop after read must not authorize a new mutation.
                if stop.load(Ordering::Acquire) {
                    break;
                }
                activity = Instant::now();
                let request = match serde_json::from_str::<Value>(text.as_str()) {
                    Ok(v)
                        if v.is_object()
                            && v["jsonrpc"] == "2.0"
                            && v["method"].is_string()
                            && v.get("id").is_none_or(|id| {
                                id.is_null()
                                    || id.is_number()
                                    || id.as_str().is_some_and(|s| s.len() <= 256)
                            }) =>
                    {
                        v
                    }
                    Ok(_) => {
                        send(
                            &mut socket,
                            &rpc_error(-32600, "Expected one JSON-RPC 2.0 object per text message"),
                        )?;
                        continue;
                    }
                    Err(_) => {
                        send(&mut socket, &rpc_error(-32700, "Invalid JSON"))?;
                        continue;
                    }
                };
                // MCP tool calls must be requests, not notifications, so the
                // client can distinguish committed edits from failed calls.
                if request["method"] == "tools/call" && request.get("id").is_none_or(Value::is_null)
                {
                    send(
                        &mut socket,
                        &rpc_error(-32600, "Tool calls require a request ID"),
                    )?;
                    continue;
                }
                let token = progress_token(&request);
                if let Some(token) = &token {
                    send(&mut socket, &progress(token, 0, "Tool request started"))?;
                }
                // The same authorization and real editor operations as HTTP.
                // This call returns only after its synchronous writes are stored.
                if cursor.0.as_deref().is_none_or(|key|!presence::exists(key,remote))
                    && matches!(request["method"].as_str(),Some("initialize"|"tools/call")) {
                    cursor.0=presence::join(remote,request["params"]["clientInfo"]["name"].as_str().unwrap_or("")).ok();
                }
                let result = if remote {
                    tunnel::remote_rpc_with_peer(request, port,cursor.0.as_deref())
                } else {
                    rpc_response(request, port,false,cursor.0.as_deref())
                };
                if stop.load(Ordering::Acquire) {
                    break;
                }
                if let Some(token) = &token {
                    send(&mut socket, &progress(token, 1, "Tool request finished"))?;
                }
                if let Some(result) = result {
                    send(&mut socket, &result)?;
                }
            }
            Ok(Message::Ping(_)) | Ok(Message::Pong(_)) => {
                activity = Instant::now();
                socket.flush()?;
            }
            Ok(Message::Close(_)) => {
                let _ = socket.flush();
                break;
            }
            Ok(Message::Binary(_)) => {
                close(
                    &mut socket,
                    CloseCode::Unsupported,
                    "Use JSON text and chunked base64 tools",
                );
                break;
            }
            Ok(Message::Frame(_)) => {}
            Err(Error::Io(e))
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) => {}
            Err(Error::Capacity(_)) => {
                close(&mut socket, CloseCode::Size, "Message exceeds 1 MiB");
                break;
            }
            Err(Error::ConnectionClosed | Error::AlreadyClosed) => break,
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

// The panel always keeps working HTTP URLs available, but tests the
// selected transport with a real JSON-RPC ping, not a TCP-only probe.
pub(crate) fn ping(url: &str) -> Result<String, String> {
    let request: Request = tungstenite::client::IntoClientRequest::into_client_request(url)
        .map_err(|_| "Invalid WebSocket endpoint")?;
    let host = request.uri().host().ok_or("Invalid WebSocket host")?;
    let secure = request.uri().scheme_str() == Some("wss");
    let port = request
        .uri()
        .port_u16()
        .unwrap_or(if secure { 443 } else { 80 });
    if !(secure && host.ends_with(".trycloudflare.com") || !secure && host == "127.0.0.1") {
        return Err("WebSocket test requires the local or generated private tunnel URL".into());
    }
    let stream = (host, port)
        .to_socket_addrs()
        .map_err(|_| "Cannot resolve the MCP host")?
        .take(4)
        .find_map(|addr| TcpStream::connect_timeout(&addr, Duration::from_secs(3)).ok())
        .ok_or("WebSocket connection failed. Check your network.")?;
    stream
        .set_read_timeout(Some(Duration::from_secs(6)))
        .map_err(|_| "Cannot set WebSocket timeout")?;
    stream
        .set_write_timeout(Some(Duration::from_secs(6)))
        .map_err(|_| "Cannot set WebSocket timeout")?;
    // The application uses no other TLS provider. Trust only the bundled
    // WebPKI roots and validate the actual WSS host, without insecure flags.
    let (mut socket, _) =
        tungstenite::client_tls_with_config(request, stream, Some(config()), None).map_err(
            |_| "WebSocket handshake failed. Check your tunnel and client compatibility.",
        )?;
    socket
        .send(Message::Text(
            r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#.into(),
        ))
        .map_err(|_| "WebSocket ping failed")?;
    let reply = socket.read().map_err(|_| "WebSocket ping timed out")?;
    let text = reply
        .into_text()
        .map_err(|_| "Invalid WebSocket reply")?
        .to_string();
    let _ = socket.close(None);
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{engine::general_purpose::STANDARD, Engine};

    fn call(
        socket: &mut tungstenite::WebSocket<TcpStream>,
        id: usize,
        method: &str,
        params: Value,
    ) -> Value {
        let request = json!({"jsonrpc":"2.0", "id":id, "method":method, "params":params});
        socket
            .send(Message::Text(request.to_string().into()))
            .unwrap();
        let result = socket.read().unwrap().into_text().unwrap();
        let json: Value = serde_json::from_str(result.as_str()).unwrap();
        assert_eq!(json["id"], id);
        json["result"].clone()
    }
    fn tool(
        socket: &mut tungstenite::WebSocket<TcpStream>,
        id: usize,
        name: &str,
        args: Value,
    ) -> Value {
        let result = call(
            socket,
            id,
            "tools/call",
            json!({"name":name,"arguments":args}),
        );
        assert_eq!(result["isError"], false, "{name}: {result}");
        result["structuredContent"].clone()
    }
    fn connect(port: u16, path: &str) -> tungstenite::WebSocket<TcpStream> {
        let stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(15)))
            .unwrap();
        tungstenite::client::client_with_config(
            format!("ws://127.0.0.1:{port}{path}"),
            stream,
            Some(config()),
        )
        .unwrap()
        .0
    }
    fn listener() -> (u16, EmbeddedServer) {
        let port = TcpListener::bind(("127.0.0.1", 0))
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        (port, EmbeddedServer::start(port).unwrap())
    }
    #[test]
    fn mixed_transport_presence_sessions_and_cleanup() {
        crate::server::with_temporary_library(||{
            let (port,server)=listener();
            let mut ws=connect(port,"/mcp/ws");
            call(&mut ws,1,"initialize",json!({"clientInfo":{"name":"Director"}}));
            let project=tool(&mut ws,2,"project_create",json!({"title":"Live presence","width":96,"height":96,"fps":24}))["id"].as_str().unwrap().to_owned();
            let post=|method:&str,body:Value,headers:&str|{
                let body=if method=="DELETE"{String::new()}else{body.to_string()};
                let mut sock=TcpStream::connect(("127.0.0.1",port)).unwrap();
                sock.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
                write!(sock,"{method} /mcp HTTP/1.1\r\nHost: localhost:{port}\r\n{headers}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",body.len()).unwrap();
                let mut response=String::new();sock.read_to_string(&mut response).unwrap();response
            };
            let init=post("POST",json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"clientInfo":{"name":"Sound mixer"}}}),"");
            let header=init.lines().find(|line|line.starts_with("Mcp-Session-Id: ")).unwrap();
            let header=format!("{header}\r\n");
            let step=post("POST",json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"presence_move","arguments":{"project_id":project,"x":0.55,"y":0.82}}}),&header);
            let v:Value=serde_json::from_str(step.split_once("\r\n\r\n").unwrap().1).unwrap();
            assert_eq!(v["result"]["isError"],false);
            let a=tool(&mut ws,3,"presence_move",json!({"project_id":project,"x":0.22,"y":0.33}));
            assert_ne!(v["result"]["structuredContent"]["color"],a["color"]);
            let both=tool(&mut ws,4,"presence_list",json!({"project_id":project}));
            assert_eq!(both["agents"].as_array().unwrap().len(),2);
            let fox=tool(&mut ws,7,"pet_update",json!({"project_id":project,"phase":"thinking","message":"Checking timing"}));
            assert_eq!(fox["phase"],"thinking");
            let fox_update=post("POST",json!({"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"pet_update","arguments":{"project_id":project,"phase":"idea","message":"An idea from HTTP"}}}),&header);
            let fx:Value=serde_json::from_str(fox_update.split_once("\r\n\r\n").unwrap().1).unwrap();
            assert_eq!(fx["result"]["structuredContent"]["phase"],"idea");
            let observed=tool(&mut ws,9,"pet_status",json!({"project_id":project}));
            assert_eq!(observed["phase"],"idea");
            let bridge=crate::server::poll_view(json!({"pet_request":null,"editor":{"project_id":project},"busy":true})).unwrap();
            assert_eq!(bridge["pet"]["phase"],"idea");
            let done=post("DELETE",Value::Null,&header);
            assert!(done.starts_with("HTTP/1.1 204"));
            let remaining=tool(&mut ws,5,"presence_list",json!({"project_id":project}));
            assert_eq!(remaining["agents"].as_array().unwrap().len(),1);
            ws.close(None).unwrap();
            drop(server);
        });
    }
    #[test]
    fn live_socket_commits_sequential_tools_and_transfers_media() {
        crate::server::with_temporary_library(|| {
            let (port, server) = listener();
            let mut socket = connect(port, "/mcp/ws");
            let init = call(&mut socket, 1, "initialize", json!({}));
            assert_eq!(init["serverInfo"]["name"], "exomotion-local");
            let project = tool(
                &mut socket,
                2,
                "project_create",
                json!({"title":"WebSocket test","width":96,"height":96,"fps":24}),
            );
            let layer = tool(
                &mut socket,
                3,
                "layer_add",
                json!({"kind":"shape","shape":"Rectangle","name":"Immediate"}),
            );
            let active = active_project().unwrap();
            assert_eq!(active.id, project["id"]);
            assert_eq!(active.metadata[LAYERS_KEY][0]["id"], layer["layer"]["id"]);
            // HTTP remains available while the persistent WebSocket is open.
            let result = ping(&format!("ws://127.0.0.1:{port}/mcp/ws")).unwrap();
            assert_eq!(
                serde_json::from_str::<Value>(&result).unwrap()["result"],
                json!({})
            );
            let mut http = TcpStream::connect(("127.0.0.1", port)).unwrap();
            write!(
                http,
                "GET /mcp HTTP/1.1\r\nHost: localhost:{port}\r\nConnection: close\r\n\r\n"
            )
            .unwrap();
            let mut response = String::new();
            http.read_to_string(&mut response).unwrap();
            assert!(response.contains("websocket"));
            let data = include_bytes!("tests/silent.mp4");
            let part = tool(
                &mut socket,
                4,
                "media_upload",
                json!({"name":"Sample","mime":"video/mp4","bytes":data.len(),"offset":0,"data_base64":STANDARD.encode(&data[..20])}),
            );
            let done = tool(
                &mut socket,
                5,
                "media_upload",
                json!({"upload_id":part["upload_id"],"offset":20,"data_base64":STANDARD.encode(&data[20..])}),
            );
            assert_eq!(done["complete"], true);
            tool(
                &mut socket,
                6,
                "media_layer_add",
                json!({"upload_id":part["upload_id"]}),
            );
            let job = tool(
                &mut socket,
                7,
                "project_export",
                json!({"format":"zip","project_id":project["id"]}),
            );
            let started = Instant::now();
            loop {
                let status = tool(&mut socket, 8, "export_status", json!({"id":job["id"]}));
                if status["progress"] == 100 {
                    break;
                }
                assert!(started.elapsed() < Duration::from_secs(30));
                thread::sleep(Duration::from_millis(10));
            }
            let mut offset = 0;
            let mut downloaded = Vec::new();
            loop {
                let chunk = tool(
                    &mut socket,
                    9,
                    "export_download",
                    json!({"id":job["id"],"offset":offset,"length":384*1024}),
                );
                downloaded.extend(
                    STANDARD
                        .decode(chunk["data_base64"].as_str().unwrap())
                        .unwrap(),
                );
                if chunk["eof"] == true {
                    break;
                }
                offset = chunk["next_offset"].as_u64().unwrap();
            }
            assert!(downloaded.starts_with(b"PK"));
            let _ = socket.close(None);
            drop(server);
        });
    }
    #[test]
    fn private_gateway_preserves_auth_policy_and_progress() {
        crate::server::with_temporary_library(|| {
            let listener = bind_local_listener(0).unwrap();
            let port = listener.local_addr().unwrap().port();
            let shutdown = Arc::new(AtomicBool::new(false));
            let stop = shutdown.clone();
            let worker = thread::spawn(move || {
                let mut sockets = Pool::with_shutdown(stop.clone());
                while !stop.load(Ordering::Acquire) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            stream
                                .set_read_timeout(Some(Duration::from_secs(1)))
                                .unwrap();
                            stream
                                .set_write_timeout(Some(Duration::from_secs(1)))
                                .unwrap();
                            serve_request(
                                stream,
                                port,
                                Some(("private-test", &stop)),
                                |_, _| unreachable!(),
                                |s, request| sockets.start(s, request, port, true),
                            )
                            .unwrap();
                        }
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(5))
                        }
                        Err(e) => panic!("{e}"),
                    }
                }
            });
            // Wrong private key is rejected before WebSocket upgrade.
            let stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
            let bad = tungstenite::client(format!("ws://127.0.0.1:{port}/s/wrong/mcp/ws"), stream);
            assert!(
                matches!(bad, Err(tungstenite::HandshakeError::Failure(Error::Http(response))) if response.status().as_u16()==401)
            );
            let mut socket = connect(port, "/s/private-test/mcp/ws");
            assert_eq!(call(&mut socket, 1, "ping", json!({})), json!({}));
            let tools = call(&mut socket, 2, "tools/list", json!({}));
            assert!(tools["tools"]
                .as_array()
                .unwrap()
                .iter()
                .any(|t| t["name"] == "media_upload"));
            assert!(!tools["tools"]
                .as_array()
                .unwrap()
                .iter()
                .any(|t| t["name"] == "project_import"));
            // Disallowed native-only operations still return JSON-RPC error.
            socket.send(Message::Text(json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"project_import","arguments":{}}}).to_string().into())).unwrap();
            let denied: Value =
                serde_json::from_str(socket.read().unwrap().into_text().unwrap().as_str()).unwrap();
            assert_eq!(denied["error"]["code"], -32601);
            tool(
                &mut socket,
                4,
                "project_create",
                json!({"title":"Gateway test","width":96,"height":96,"fps":24}),
            );
            socket.send(Message::Text(json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"_meta":{"progressToken":"layer-1"},"name":"layer_add","arguments":{"kind":"shape","shape":"Rectangle"}}}).to_string().into())).unwrap();
            for n in 0..=1 {
                let note: Value =
                    serde_json::from_str(socket.read().unwrap().into_text().unwrap().as_str())
                        .unwrap();
                assert_eq!(note["method"], "notifications/progress");
                assert_eq!(note["params"]["progressToken"], "layer-1");
                assert_eq!(note["params"]["progress"], n);
            }
            let done: Value =
                serde_json::from_str(socket.read().unwrap().into_text().unwrap().as_str()).unwrap();
            assert_eq!(done["id"], 5);
            assert_eq!(done["result"]["isError"], false);
            let current = active_project().unwrap();
            assert_eq!(current.metadata[LAYERS_KEY].as_array().unwrap().len(), 1);
            shutdown.store(true, Ordering::Release);
            worker.join().unwrap();
            assert!(matches!(socket.read(), Ok(Message::Close(_)) | Err(_)));
        });
    }
    #[test]
    fn oversized_messages_are_not_accepted() {
        let (port, server) = listener();
        let mut socket = connect(port, "/mcp/ws");
        // The server may reject the frame from its header before the sender
        // finishes writing the payload. Both an early broken pipe/reset and
        // receiving a close are valid rejections; a normal reply is not.
        if let Err(error) = socket.send(Message::Text("x".repeat(LIMIT + 1).into())) {
            assert!(
                matches!(error, Error::Io(ref e) if matches!(e.kind(), io::ErrorKind::BrokenPipe | io::ErrorKind::ConnectionReset | io::ErrorKind::ConnectionAborted))
            );
        }
        assert!(matches!(socket.read(), Ok(Message::Close(_)) | Err(_)));
        drop(server);
    }
    #[test]
    fn invalid_message_origin_limits_and_revocation() {
        let (port, server) = listener();
        let mut socket = connect(port, "/mcp/ws");
        socket.send(Message::Text("not-json".into())).unwrap();
        let response = socket.read().unwrap().into_text().unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(response.as_str()).unwrap()["error"]["code"],
            -32700
        );
        let mut http = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(http,"GET /mcp/ws HTTP/1.1\r\nHost: localhost:{port}\r\nOrigin: https://evil.example\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\r\n").unwrap();
        let mut response = String::new();
        http.read_to_string(&mut response).unwrap();
        assert!(response.starts_with("HTTP/1.1 403 Forbidden"));
        // Fill the bounded connection pool; the next connection is rejected.
        let others=(1..MAX_CLIENTS).map(|_|connect(port,"/mcp/ws")).collect::<Vec<_>>();
        let extra = TcpStream::connect(("127.0.0.1", port)).unwrap();
        assert!(tungstenite::client(format!("ws://127.0.0.1:{port}/mcp/ws"), extra).is_err());
        drop(server);
        assert!(matches!(socket.read(), Ok(Message::Close(_)) | Err(_)));
        drop(others);
    }
}
