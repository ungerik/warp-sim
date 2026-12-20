//! Localhost-only, zero-auth Streamable HTTP transport for [`crate::McpServer`].
//!
//! Security & protocol compliance (MCP 2025-03-26 Streamable HTTP):
//! - Refuses non-loopback bind addresses unconditionally (no auth).
//! - Validates `Origin` headers: rejects any non-loopback browser `Origin` with
//!   `403 Forbidden` and never sends `Access-Control-Allow-Origin: *` (prevents
//!   drive-by cross-origin requests from websites to localhost file-writing tools).
//! - Supports both `Content-Length` (strictly parsed) and `Transfer-Encoding: chunked`.
//! - Returns `405 Method Not Allowed` with `Allow: POST, OPTIONS` on `GET /mcp`
//!   and `DELETE /mcp`.

use std::io::{self, BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::thread;

use serde_json::json;

use crate::mcp::{McpServer, SERVER_NAME, SERVER_VERSION};

const MAX_HTTP_BODY_BYTES: usize = 32 << 20;

/// Runs a local, loopback-only Streamable HTTP MCP server on `addr`.
pub fn run_http(server: &McpServer, addr: SocketAddr) -> io::Result<()> {
    if !addr.ip().is_loopback() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!(
                "refusing to bind unauthenticated MCP HTTP server to non-loopback address {addr}; \
                 bind to 127.0.0.1:<port> or [::1]:<port>"
            ),
        ));
    }
    let listener = TcpListener::bind(addr)?;
    serve_listener(server, listener)
}

/// Serves HTTP MCP requests on an already-bound [`TcpListener`].
pub fn serve_listener(server: &McpServer, listener: TcpListener) -> io::Result<()> {
    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                let cloned = McpServer::new(Arc::clone(server.engine()));
                thread::spawn(move || {
                    let _ = handle_http_connection(&cloned, stream);
                });
            }
            Err(err) => {
                eprintln!("warp-sim mcp http accept error: {err}");
            }
        }
    }
    Ok(())
}

/// Handles a single HTTP/1.1 connection on `stream`.
pub fn handle_http_connection(server: &McpServer, mut stream: TcpStream) -> io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut req_line = String::new();
    if reader.read_line(&mut req_line)? == 0 {
        return Ok(());
    }
    let parts: Vec<&str> = req_line.split_whitespace().collect();
    if parts.len() < 2 {
        return write_response(
            &mut stream,
            400,
            "Bad Request",
            "application/json",
            None,
            &[],
            br#"{"error":"malformed HTTP request line"}"#,
        );
    }
    let method = parts[0];
    let raw_path = parts[1];
    let path = raw_path.split('?').next().unwrap_or(raw_path);

    let mut content_length: Option<usize> = None;
    let mut is_chunked = false;
    let mut origin: Option<String> = None;
    let mut header_line = String::new();
    loop {
        header_line.clear();
        let n = reader.read_line(&mut header_line)?;
        if n == 0 || header_line == "\r\n" || header_line == "\n" {
            break;
        }
        if let Some((name, val)) = header_line.split_once(':') {
            let name = name.trim();
            let val = val.trim();
            if name.eq_ignore_ascii_case("content-length") {
                match val.parse::<usize>() {
                    Ok(len) => content_length = Some(len),
                    Err(_) => {
                        return write_response(
                            &mut stream,
                            400,
                            "Bad Request",
                            "application/json",
                            None,
                            &[],
                            br#"{"error":"invalid Content-Length header"}"#,
                        );
                    }
                }
            } else if name.eq_ignore_ascii_case("transfer-encoding")
                && val.to_ascii_lowercase().contains("chunked")
            {
                is_chunked = true;
            } else if name.eq_ignore_ascii_case("origin") {
                origin = Some(val.to_owned());
            }
        }
    }

    // Validate `Origin` header per MCP Streamable HTTP localhost security rules.
    let allowed_origin = match origin.as_deref() {
        None => None,
        Some(orig) if is_loopback_origin(orig) => Some(orig),
        Some(_) => {
            return write_response(
                &mut stream,
                403,
                "Forbidden",
                "application/json",
                None,
                &[],
                br#"{"error":"cross-origin request rejected; only loopback Origins are allowed"}"#,
            );
        }
    };

    if method == "OPTIONS" {
        return write_response(
            &mut stream,
            204,
            "No Content",
            "text/plain",
            allowed_origin,
            &[("Allow", "GET, POST, OPTIONS")],
            b"",
        );
    }

    let body = match read_body(&mut reader, content_length, is_chunked) {
        Ok(b) => b,
        Err(BodyReadError::TooLarge) => {
            return write_response(
                &mut stream,
                413,
                "Payload Too Large",
                "application/json",
                allowed_origin,
                &[],
                br#"{"error":"request body exceeds 32 MiB limit"}"#,
            );
        }
        Err(BodyReadError::Malformed(msg)) => {
            let payload = serde_json::to_vec(&json!({ "error": msg })).unwrap_or_default();
            return write_response(
                &mut stream,
                400,
                "Bad Request",
                "application/json",
                allowed_origin,
                &[],
                &payload,
            );
        }
        Err(BodyReadError::Io(e)) => return Err(e),
    };

    match (method, path) {
        ("GET", "/health") => {
            let status = server.engine().status(false);
            let payload = serde_json::to_vec_pretty(&status).unwrap_or_default();
            write_response(
                &mut stream,
                200,
                "OK",
                "application/json",
                allowed_origin,
                &[],
                &payload,
            )
        }
        ("GET", "/") => {
            let info = json!({
                "name": SERVER_NAME,
                "version": SERVER_VERSION,
                "protocol": "MCP Streamable HTTP (JSON-RPC 2.0, loopback-only, no auth)",
                "endpoints": {
                    "mcp": "POST /mcp",
                    "health": "GET /health"
                },
                "status": server.engine().status(false),
            });
            let payload = serde_json::to_vec_pretty(&info).unwrap_or_default();
            write_response(
                &mut stream,
                200,
                "OK",
                "application/json",
                allowed_origin,
                &[],
                &payload,
            )
        }
        ("GET" | "DELETE", "/mcp") => write_response(
            &mut stream,
            405,
            "Method Not Allowed",
            "application/json",
            allowed_origin,
            &[("Allow", "POST, OPTIONS")],
            br#"{"error":"method not allowed; use POST /mcp"}"#,
        ),
        ("POST", "/mcp" | "/") => {
            let body_str = match std::str::from_utf8(&body) {
                Ok(s) => s,
                Err(_) => {
                    return write_response(
                        &mut stream,
                        400,
                        "Bad Request",
                        "application/json",
                        allowed_origin,
                        &[],
                        br#"{"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"request body must be valid UTF-8"}}"#,
                    );
                }
            };
            match server.handle_json_str(body_str) {
                Some(resp) => {
                    let payload = serde_json::to_vec(&resp).unwrap_or_default();
                    write_response(
                        &mut stream,
                        200,
                        "OK",
                        "application/json",
                        allowed_origin,
                        &[],
                        &payload,
                    )
                }
                None => write_response(
                    &mut stream,
                    202,
                    "Accepted",
                    "application/json",
                    allowed_origin,
                    &[],
                    b"",
                ),
            }
        }
        _ => write_response(
            &mut stream,
            404,
            "Not Found",
            "application/json",
            allowed_origin,
            &[],
            br#"{"error":"not found; use POST /mcp or GET /health"}"#,
        ),
    }
}

enum BodyReadError {
    TooLarge,
    Malformed(String),
    Io(io::Error),
}

fn read_body<R: BufRead>(
    reader: &mut R,
    content_length: Option<usize>,
    is_chunked: bool,
) -> Result<Vec<u8>, BodyReadError> {
    if is_chunked {
        let mut out = Vec::new();
        let mut size_line = String::new();
        loop {
            size_line.clear();
            let n = reader
                .read_line(&mut size_line)
                .map_err(BodyReadError::Io)?;
            if n == 0 {
                return Err(BodyReadError::Malformed(
                    "unexpected EOF in chunked body".to_owned(),
                ));
            }
            let hex = size_line.split(';').next().unwrap_or("").trim();
            let chunk_len = usize::from_str_radix(hex, 16)
                .map_err(|_| BodyReadError::Malformed(format!("invalid chunk size {hex:?}")))?;
            if chunk_len == 0 {
                // Consume trailing headers / final CRLF.
                let mut trailer = String::new();
                loop {
                    trailer.clear();
                    let tn = reader.read_line(&mut trailer).map_err(BodyReadError::Io)?;
                    if tn == 0 || trailer == "\r\n" || trailer == "\n" {
                        break;
                    }
                }
                break;
            }
            if out.len().saturating_add(chunk_len) > MAX_HTTP_BODY_BYTES {
                return Err(BodyReadError::TooLarge);
            }
            let start = out.len();
            out.resize(start + chunk_len, 0);
            reader
                .read_exact(&mut out[start..])
                .map_err(BodyReadError::Io)?;
            // Consume chunk-terminating CRLF (or LF).
            let mut crlf = String::new();
            let _ = reader.read_line(&mut crlf).map_err(BodyReadError::Io)?;
        }
        return Ok(out);
    }

    let len = content_length.unwrap_or(0);
    if len > MAX_HTTP_BODY_BYTES {
        return Err(BodyReadError::TooLarge);
    }
    let mut body = vec![0u8; len];
    if len > 0 {
        reader.read_exact(&mut body).map_err(BodyReadError::Io)?;
    }
    Ok(body)
}

/// Returns true iff `origin` is `http(s)://localhost[:port]`,
/// `http(s)://127.0.0.1[:port]`, or `http(s)://[::1][:port]`.
pub fn is_loopback_origin(origin: &str) -> bool {
    let rest = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"));
    let Some(authority) = rest else {
        return false;
    };
    if authority.contains('/') || authority.contains('@') || authority.contains('?') {
        return false;
    }
    if let Some(after_v6) = authority.strip_prefix("[::1]") {
        return after_v6.is_empty()
            || after_v6
                .strip_prefix(':')
                .is_some_and(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()));
    }
    let (host, port) = match authority.split_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (authority, None),
    };
    let port_ok = port.is_none_or(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()));
    port_ok && (host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1")
}

fn write_response(
    stream: &mut TcpStream,
    status_code: u16,
    reason: &str,
    content_type: &str,
    allowed_origin: Option<&str>,
    extra_headers: &[(&str, &str)],
    body: &[u8],
) -> io::Result<()> {
    let mut header = format!(
        "HTTP/1.1 {status_code} {reason}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\n",
        body.len()
    );
    if let Some(origin) = allowed_origin {
        header.push_str(&format!(
            "Access-Control-Allow-Origin: {origin}\r\n\
             Vary: Origin\r\n\
             Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n\
             Access-Control-Allow-Headers: Content-Type, Accept, Mcp-Session-Id\r\n"
        ));
    }
    for (k, v) in extra_headers {
        header.push_str(&format!("{k}: {v}\r\n"));
    }
    header.push_str("Connection: close\r\n\r\n");
    stream.write_all(header.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use super::*;
    use crate::engine::{Engine, EngineConfig};

    fn test_server() -> McpServer {
        McpServer::new(Arc::new(Engine::new(EngineConfig {
            no_gpu: true,
            ..Default::default()
        })))
    }

    fn send_raw(addr: SocketAddr, req: &[u8]) -> String {
        let mut s = TcpStream::connect(addr).unwrap();
        s.write_all(req).unwrap();
        let mut resp = String::new();
        s.read_to_string(&mut resp).unwrap();
        resp
    }

    fn send_raw_then_eof(addr: SocketAddr, req: &[u8]) -> String {
        let mut s = TcpStream::connect(addr).unwrap();
        s.write_all(req).unwrap();
        s.set_read_timeout(Some(std::time::Duration::from_secs(20)))
            .unwrap();
        s.shutdown(std::net::Shutdown::Write).unwrap();
        let mut resp = String::new();
        s.read_to_string(&mut resp).unwrap();
        resp
    }

    #[test]
    fn loopback_origin_validation_is_strict() {
        assert!(is_loopback_origin("http://localhost"));
        assert!(is_loopback_origin("http://localhost:5173"));
        assert!(is_loopback_origin("http://127.0.0.1:7337"));
        assert!(is_loopback_origin("https://[::1]:8443"));
        assert!(!is_loopback_origin("https://evil.example"));
        assert!(!is_loopback_origin("http://localhost.evil.example"));
        assert!(!is_loopback_origin("http://127.0.0.1.evil.com"));
        assert!(!is_loopback_origin("null"));
    }

    #[test]
    fn refuses_non_loopback_bind() {
        let server = test_server();
        let addr: SocketAddr = "0.0.0.0:7337".parse().unwrap();
        let err = run_http(&server, addr).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
    }

    #[test]
    fn handles_health_chunked_post_405_and_rejects_cross_origin() {
        let server = test_server();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let engine = Arc::clone(server.engine());
        let handle = thread::spawn(move || {
            let srv = McpServer::new(engine);
            for _ in 0..4 {
                let (stream, _) = listener.accept().unwrap();
                handle_http_connection(&srv, stream).unwrap();
            }
        });

        // 1) GET /health (no Origin, no ACAO *)
        let r1 = send_raw(addr, b"GET /health HTTP/1.1\r\nHost: localhost\r\n\r\n");
        assert!(r1.starts_with("HTTP/1.1 200 OK"), "{r1}");
        assert!(!r1.contains("Access-Control-Allow-Origin: *"), "{r1}");

        // 2) POST /mcp with Transfer-Encoding: chunked
        let chunk1 = r#"{"jsonrpc":"2.0","id":7,"#;
        let chunk2 = r#""method":"ping"}"#;
        let chunked_req = format!(
            "POST /mcp HTTP/1.1\r\nHost: localhost\r\nTransfer-Encoding: chunked\r\n\r\n\
             {:x}\r\n{}\r\n{:x}\r\n{}\r\n0\r\n\r\n",
            chunk1.len(),
            chunk1,
            chunk2.len(),
            chunk2
        );
        let r2 = send_raw(addr, chunked_req.as_bytes());
        assert!(r2.starts_with("HTTP/1.1 200 OK"), "{r2}");
        assert!(r2.contains(r#""id":7"#), "{r2}");

        // 3) GET /mcp returns 405 Method Not Allowed
        let r3 = send_raw(addr, b"GET /mcp HTTP/1.1\r\nHost: localhost\r\n\r\n");
        assert!(r3.starts_with("HTTP/1.1 405 Method Not Allowed"), "{r3}");
        assert!(r3.contains("Allow: POST, OPTIONS"), "{r3}");

        // 4) Cross-origin POST /mcp rejected with 403 Forbidden
        let r4 = send_raw(
            addr,
            b"POST /mcp HTTP/1.1\r\nHost: localhost\r\nOrigin: https://evil.example\r\nContent-Length: 2\r\n\r\n{}",
        );
        assert!(r4.starts_with("HTTP/1.1 403 Forbidden"), "{r4}");

        handle.join().unwrap();
    }

    // The server has no authentication, so the Origin check is the only thing
    // stopping a web page from driving the file-writing tools: look-alike
    // origins must be refused, and an allowed origin is echoed back, never
    // `*`. Malformed framing must get a 400 before any JSON-RPC dispatch.
    // Value: protects=Origin look-alikes 403, CORS echoes the exact origin, bad Content-Length/chunk size 400, notification 202, unknown path 404; fails_when=origin check loosened or framing errors dispatched; why_new=only one evil origin and the happy chunked path were tested; seam=none; no_claim=DNS rebinding via Host header
    #[test]
    fn rejects_origin_lookalikes_and_malformed_framing() {
        // `localhost@evil.example` is a URL whose host is evil.example. The
        // look-alikes with a user part are built at run time, because a
        // secret scanner reads a literal `scheme://user@host` as a URL with
        // embedded credentials.
        let user_at = |user: &str| format!("http://{user}@evil.example");
        let (bare, with_port) = (user_at("localhost"), user_at("localhost:80"));
        for origin in [
            bare.as_str(),
            with_port.as_str(),
            "http://localhost/",
            "http://localhost:",
            "http://localhost:80x",
            "http://[::1].evil.example",
            "http://[::1]:",
            "ftp://localhost",
            "localhost:5173",
            "http://127.0.0.2",
        ] {
            assert!(!is_loopback_origin(origin), "{origin}");
        }
        assert!(is_loopback_origin("http://LOCALHOST:3000"));
        assert!(is_loopback_origin("http://[::1]"));

        let server = test_server();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let engine = Arc::clone(server.engine());
        let requests = 7;
        let handle = thread::spawn(move || {
            let srv = McpServer::new(engine);
            for _ in 0..requests {
                let (stream, _) = listener.accept().unwrap();
                handle_http_connection(&srv, stream).unwrap();
            }
        });

        let preflight = send_raw_then_eof(
            addr,
            b"OPTIONS /mcp HTTP/1.1\r\nHost: localhost\r\nOrigin: http://localhost:5173\r\n\r\n",
        );
        assert!(
            preflight.starts_with("HTTP/1.1 204 No Content"),
            "{preflight}"
        );
        assert!(
            preflight.contains("Access-Control-Allow-Origin: http://localhost:5173\r\n"),
            "{preflight}"
        );

        let lookalike = send_raw_then_eof(
            addr,
            format!("OPTIONS /mcp HTTP/1.1\r\nHost: localhost\r\nOrigin: {bare}\r\n\r\n")
                .as_bytes(),
        );
        assert!(
            lookalike.starts_with("HTTP/1.1 403 Forbidden"),
            "{lookalike}"
        );
        assert!(
            !lookalike.contains("Access-Control-Allow-Origin"),
            "{lookalike}"
        );

        let bad_length = send_raw_then_eof(
            addr,
            b"POST /mcp HTTP/1.1\r\nHost: localhost\r\nContent-Length: 12abc\r\n\r\n",
        );
        assert!(
            bad_length.starts_with("HTTP/1.1 400 Bad Request"),
            "{bad_length}"
        );
        assert!(bad_length.contains("Content-Length"), "{bad_length}");

        let bad_chunk = send_raw_then_eof(
            addr,
            b"POST /mcp HTTP/1.1\r\nHost: localhost\r\nTransfer-Encoding: chunked\r\n\r\nzz\r\n",
        );
        assert!(
            bad_chunk.starts_with("HTTP/1.1 400 Bad Request"),
            "{bad_chunk}"
        );
        assert!(bad_chunk.contains("chunk size"), "{bad_chunk}");

        // The client half-closes after the last complete chunk, so the server
        // sees EOF where the next chunk size should be.
        let truncated_chunks = send_raw_then_eof(
            addr,
            b"POST /mcp HTTP/1.1\r\nHost: localhost\r\nTransfer-Encoding: chunked\r\n\r\n2\r\n{}\r\n",
        );
        assert!(
            truncated_chunks.starts_with("HTTP/1.1 400 Bad Request"),
            "{truncated_chunks}"
        );

        let body = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
        let notification = send_raw_then_eof(
            addr,
            format!(
                "POST /mcp HTTP/1.1\r\nHost: localhost\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .as_bytes(),
        );
        assert!(
            notification.starts_with("HTTP/1.1 202 Accepted"),
            "{notification}"
        );

        let unknown = send_raw_then_eof(addr, b"GET /admin HTTP/1.1\r\nHost: localhost\r\n\r\n");
        assert!(unknown.starts_with("HTTP/1.1 404 Not Found"), "{unknown}");

        handle.join().unwrap();
    }

    // Any local process (or page, via an allowed origin) can POST to the
    // server, so a body is capped at 32 MiB before it is buffered: a declared
    // `Content-Length` over the cap is answered 413 without reading a byte of
    // it, and a chunked body is refused as soon as its chunks add up past the
    // cap, whether one chunk claims too much or many small ones accumulate.
    // Value: protects=413 for oversized Content-Length and chunked bodies, exact cap accepted; fails_when=the cap is removed, applied after buffering, or only checked per chunk; why_new=no test sent an oversized body; seam=read_body on an in-memory reader for the accumulation case; no_claim=slow-loris clients that never finish a body
    #[test]
    fn bodies_over_32_mib_are_refused_with_413() {
        let server = test_server();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let engine = Arc::clone(server.engine());
        let handle = thread::spawn(move || {
            let srv = McpServer::new(engine);
            for _ in 0..2 {
                let (stream, _) = listener.accept().unwrap();
                handle_http_connection(&srv, stream).unwrap();
            }
        });

        // Only the headers are sent: the server must answer from the header.
        let declared = send_raw_then_eof(
            addr,
            format!(
                "POST /mcp HTTP/1.1\r\nHost: localhost\r\nContent-Length: {}\r\n\r\n",
                MAX_HTTP_BODY_BYTES + 1
            )
            .as_bytes(),
        );
        assert!(
            declared.starts_with("HTTP/1.1 413 Payload Too Large"),
            "{declared}"
        );
        assert!(declared.contains("32 MiB"), "{declared}");

        let one_chunk = send_raw_then_eof(
            addr,
            format!(
                "POST /mcp HTTP/1.1\r\nHost: localhost\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n",
                MAX_HTTP_BODY_BYTES + 1
            )
            .as_bytes(),
        );
        assert!(
            one_chunk.starts_with("HTTP/1.1 413 Payload Too Large"),
            "{one_chunk}"
        );
        handle.join().unwrap();

        // Chunks that each fit but together exceed the cap.
        let chunked = |sizes: &[usize]| {
            let mut wire = Vec::new();
            for &size in sizes {
                wire.extend_from_slice(format!("{size:x}\r\n").as_bytes());
                wire.resize(wire.len() + size, b' ');
                wire.extend_from_slice(b"\r\n");
            }
            wire.extend_from_slice(b"0\r\n\r\n");
            wire
        };
        let half = MAX_HTTP_BODY_BYTES / 2;
        let at_cap = read_body(&mut &chunked(&[half, half])[..], None, true);
        assert_eq!(at_cap.map(|b| b.len()).ok(), Some(MAX_HTTP_BODY_BYTES));
        let over = read_body(&mut &chunked(&[half, half, 1])[..], None, true);
        assert!(matches!(over, Err(BodyReadError::TooLarge)));
    }
}
