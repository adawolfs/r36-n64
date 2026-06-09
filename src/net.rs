//! Network layer for the ESP32 link.
//!
//! Two transports, both synchronous and TLS-free so the binary stays a clean static
//! musl build:
//! - a WebSocket client (`Connection`) for the low-latency input channel (`ws://<ip>/ws`)
//! - hand-rolled HTTP `POST`/`GET` for ROM/save transfer (`/api/rom`, `/api/save`)
//!
//! The WebSocket also carries periodic `state` frames; `Connection` parses two fields
//! from them — the persisted-save sequence and the cartridge title — so the app can
//! auto-sync an N64 in-game save to the handheld.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};

/// A best-effort WebSocket connection to the ESP32. The socket is non-blocking so the
/// input loop never stalls; outgoing input frames are fire-and-forget (a dropped frame
/// is superseded by the next state change).
pub struct Connection {
    ws: WebSocket<MaybeTlsStream<TcpStream>>,
    alive: bool,
    /// Latest `saveWriteSeq` from the state stream — bumps immediately on each console
    /// save-RAM write (i.e. while the player saves in-game), unlike the persisted
    /// sequence which only advances when flash is flushed (at power-off during play).
    save_write_seq: Option<u64>,
    /// Most recent cartridge title from the state stream.
    title: Option<String>,
}

impl Connection {
    /// Connects to `ws://<addr>/ws`. `addr` is `host:port` (port usually 80).
    pub fn connect(addr: &str) -> Result<Self, String> {
        let url = format!("ws://{}/ws", addr);
        let (ws, _resp) = tungstenite::connect(url.as_str()).map_err(|e| e.to_string())?;
        if let MaybeTlsStream::Plain(stream) = ws.get_ref() {
            let _ = stream.set_nonblocking(true);
        }
        Ok(Self {
            ws,
            alive: true,
            save_write_seq: None,
            title: None,
        })
    }

    pub fn is_alive(&self) -> bool {
        self.alive
    }

    /// Latest console save-RAM write sequence seen in the state stream, if any. Bumps
    /// while the player saves in-game; the app debounces it to trigger a sync.
    pub fn save_write_seq(&self) -> Option<u64> {
        self.save_write_seq
    }

    /// Most recent cartridge title reported by the device, if any.
    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    /// Asks the device to push a fresh state frame. Used periodically so save activity
    /// is observed even when the player isn't sending input.
    pub fn request_state(&mut self) {
        self.send_text("{\"type\":\"state\"}".to_string());
    }

    /// Sends a digital control change, e.g. `{"type":"input","control":"A","pressed":true}`.
    pub fn send_button(&mut self, control: &str, pressed: bool) {
        let msg = format!(
            "{{\"type\":\"input\",\"control\":\"{}\",\"pressed\":{}}}",
            control, pressed
        );
        self.send_text(msg);
    }

    /// Sends the analog stick position, e.g. `{"type":"stick","x":-40,"y":12}`.
    pub fn send_stick(&mut self, x: i8, y: i8) {
        let msg = format!("{{\"type\":\"stick\",\"x\":{},\"y\":{}}}", x, y);
        self.send_text(msg);
    }

    fn send_text(&mut self, text: String) {
        if !self.alive {
            return;
        }
        match self.ws.send(Message::Text(text)) {
            Ok(()) => {}
            Err(tungstenite::Error::Io(ref e)) if e.kind() == std::io::ErrorKind::WouldBlock => {
                // Buffered by tungstenite; flushed on a later pump().
            }
            Err(_) => self.alive = false,
        }
    }

    /// Drains incoming frames (state JSON we don't use here) and flushes pending
    /// writes. Call once per loop. Detects a dropped connection.
    pub fn pump(&mut self) {
        if !self.alive {
            return;
        }
        // Flush any buffered outgoing frames.
        match self.ws.flush() {
            Ok(()) => {}
            Err(tungstenite::Error::Io(ref e)) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(_) => {
                self.alive = false;
                return;
            }
        }
        // Drain incoming frames so the socket buffer never backs up, inspecting state
        // frames for the persisted-save sequence + title.
        loop {
            match self.ws.read() {
                Ok(Message::Close(_)) => {
                    self.alive = false;
                    break;
                }
                Ok(Message::Text(text)) => self.observe_state(&text),
                Ok(_) => continue,
                Err(tungstenite::Error::Io(ref e))
                    if e.kind() == std::io::ErrorKind::WouldBlock =>
                {
                    break;
                }
                Err(tungstenite::Error::ConnectionClosed)
                | Err(tungstenite::Error::AlreadyClosed) => {
                    self.alive = false;
                    break;
                }
                Err(_) => break,
            }
        }
    }

    /// Parses a `state` frame for `saveWriteSeq` and `title`. The app debounces the
    /// write sequence to decide when an in-game save has settled.
    fn observe_state(&mut self, text: &str) {
        if let Some(t) = json_str(text, "title") {
            self.title = Some(t);
        }
        if let Some(seq) = json_u64(text, "saveWriteSeq") {
            self.save_write_seq = Some(seq);
        }
    }

    pub fn close(&mut self) {
        let _ = self.ws.close(None);
        let _ = self.ws.flush();
        self.alive = false;
    }
}

/// Uploads a file body to the ESP32 over plain HTTP. Returns the HTTP status code on a
/// completed exchange, or an error string on a transport failure.
///
/// `addr` is `host:port`; `path` is e.g. `/api/rom` or `/api/save`.
pub fn http_post(addr: &str, path: &str, body: &[u8]) -> Result<u16, String> {
    let sock = addr
        .to_socket_addrs()
        .map_err(|e| e.to_string())?
        .next()
        .ok_or_else(|| "could not resolve address".to_string())?;
    let mut stream =
        TcpStream::connect_timeout(&sock, Duration::from_secs(5)).map_err(|e| e.to_string())?;
    stream.set_read_timeout(Some(Duration::from_secs(15))).ok();
    stream.set_write_timeout(Some(Duration::from_secs(15))).ok();

    let header = format!(
        "POST {} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/octet-stream\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n",
        path,
        addr,
        body.len()
    );
    stream
        .write_all(header.as_bytes())
        .map_err(|e| e.to_string())?;
    stream.write_all(body).map_err(|e| e.to_string())?;
    stream.flush().map_err(|e| e.to_string())?;

    // Read enough of the response to parse the status line.
    let mut buf = [0u8; 256];
    let n = stream.read(&mut buf).map_err(|e| e.to_string())?;
    let head = String::from_utf8_lossy(&buf[..n]);
    parse_status(&head).ok_or_else(|| format!("bad response: {}", head.trim()))
}

/// Parses `HTTP/1.1 200 OK` → `200`.
fn parse_status(response: &str) -> Option<u16> {
    let line = response.lines().next()?;
    let code = line.split_whitespace().nth(1)?;
    code.parse().ok()
}

/// Downloads a body over plain HTTP. Returns the response body bytes on a 2xx status,
/// or an error string. Used for `GET /api/save`.
pub fn http_get(addr: &str, path: &str) -> Result<Vec<u8>, String> {
    let sock = addr
        .to_socket_addrs()
        .map_err(|e| e.to_string())?
        .next()
        .ok_or_else(|| "could not resolve address".to_string())?;
    let mut stream =
        TcpStream::connect_timeout(&sock, Duration::from_secs(5)).map_err(|e| e.to_string())?;
    stream.set_read_timeout(Some(Duration::from_secs(15))).ok();
    stream.set_write_timeout(Some(Duration::from_secs(15))).ok();

    let req = format!(
        "GET {} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
        path, addr
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| e.to_string())?;
    stream.flush().map_err(|e| e.to_string())?;

    // Read until the header terminator. We must NOT use read_to_end: the device's HTTP
    // server keeps the socket open (keep-alive) after sending, so waiting for EOF would
    // block until the read timeout (EAGAIN / os error 11). Read exactly Content-Length.
    let mut raw = Vec::new();
    let mut chunk = [0u8; 4096];
    let split = loop {
        if let Some(p) = find_subslice(&raw, b"\r\n\r\n") {
            break p;
        }
        match stream.read(&mut chunk) {
            Ok(0) => return Err("connection closed before headers".to_string()),
            Ok(n) => raw.extend_from_slice(&chunk[..n]),
            Err(e) => return Err(e.to_string()),
        }
    };

    let head = String::from_utf8_lossy(&raw[..split]);
    let status = parse_status(&head).ok_or_else(|| "no status line".to_string())?;
    if !(200..300).contains(&status) {
        return Err(format!("HTTP {}", status));
    }

    let mut body = raw[split + 4..].to_vec();
    match parse_content_length(&head) {
        Some(total) => {
            // Read exactly the advertised body length, then stop (don't wait for close).
            while body.len() < total {
                match stream.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => body.extend_from_slice(&chunk[..n]),
                    Err(e) => return Err(e.to_string()),
                }
            }
            body.truncate(total);
        }
        None => {
            // No Content-Length: fall back to reading until the peer closes.
            loop {
                match stream.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => body.extend_from_slice(&chunk[..n]),
                    Err(_) => break,
                }
            }
        }
    }
    Ok(body)
}

/// Case-insensitive `Content-Length` header lookup.
fn parse_content_length(head: &str) -> Option<usize> {
    head.lines()
        .find(|l| l.to_ascii_lowercase().starts_with("content-length:"))
        .and_then(|l| l.split(':').nth(1))
        .and_then(|v| v.trim().parse().ok())
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// Extracts an unsigned integer JSON field value (`"field": 123`).
fn json_u64(json: &str, field: &str) -> Option<u64> {
    let key = format!("\"{}\"", field);
    let start = json.find(&key)? + key.len();
    let rest = json[start..].trim_start_matches([' ', ':', '\t', '"']);
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    rest[..end].parse().ok()
}

/// Extracts a string JSON field value (`"field": "value"`), unescaping nothing.
fn json_str(json: &str, field: &str) -> Option<String> {
    let key = format!("\"{}\"", field);
    let start = json.find(&key)? + key.len();
    let rest = &json[start..];
    let colon = rest.find(':')?;
    let after = rest[colon + 1..].trim_start();
    let after = after.strip_prefix('"')?;
    let end = after.find('"')?;
    Some(after[..end].to_string())
}
