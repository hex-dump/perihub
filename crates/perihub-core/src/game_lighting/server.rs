//! The listener games send their state to.
//!
//! One bounded JSON POST per connection, on IPv4 loopback. The engine routes the message
//! and checks which integrations are enabled.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::error::{Error, Result};

/// A message of a game is a few kilobytes; this is far more than any.
const MAX_BODY: usize = 256 * 1024;
const MAX_HEAD: usize = 16 * 1024;
/// After a connection that could not be accepted, before the next one: the reason may last (no more files to open), and
/// the thread would spin on it. Dropping the server waits for it.
const ACCEPT_PAUSE: Duration = Duration::from_millis(200);
/// The whole request must arrive within this.
const READ_WITHIN: Duration = Duration::from_secs(2);

pub struct Server {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    addr: SocketAddr,
}

impl Server {
    /// Starts listening. A port of 0 lets the OS pick a free port in tests.
    pub fn start(port: u16, on_message: impl Fn(&str, &Value) -> HttpResult + Send + 'static) -> Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
            .map_err(|e| Error::Invalid(format!("port {port} on this computer cannot be used: {e}")))?;
        let addr = listener.local_addr()?;
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let thread = std::thread::Builder::new().name("perihub-game-lighting".into()).spawn(move || {
            serve(listener.incoming(), &flag, &on_message);
        })?;
        Ok(Self { stop, thread: Some(thread), addr })
    }

    pub fn port(&self) -> u16 {
        self.addr.port()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // The thread waits in accept: a connection wakes it.
        let _ = TcpStream::connect_timeout(&self.addr, Duration::from_millis(500));
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Answers the connections until `stop`. One that cannot be accepted does not end the listener: the interface would go on
/// saying that it listens.
fn serve(
    incoming: impl Iterator<Item = std::io::Result<TcpStream>>,
    stop: &AtomicBool,
    on_message: &impl Fn(&str, &Value) -> HttpResult,
) {
    let mut failing = false;
    for stream in incoming {
        if stop.load(Ordering::SeqCst) {
            break;
        }
        match stream {
            Ok(stream) => {
                failing = false;
                handle(stream, on_message);
            }
            Err(e) => {
                // Once, not every time while it lasts.
                if !failing {
                    log::warn!("game lighting: a connection could not be accepted: {e}");
                }
                failing = true;
                std::thread::sleep(ACCEPT_PAUSE);
            }
        }
    }
}

pub type HttpResult = std::result::Result<(), &'static str>;

fn handle(mut stream: TcpStream, on_message: &impl Fn(&str, &Value) -> HttpResult) {
    let deadline = Instant::now() + READ_WITHIN;
    let request = read_request(|buf| {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        stream.set_read_timeout(Some(left))?;
        stream.read(buf)
    });
    // A panic while routing a message ends this request, not the listener.
    let routed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        request.and_then(|(path, body)| on_message(&path, &body))
    }));
    let status = routed
        .unwrap_or_else(|_| {
            log::error!("game lighting: a message made PeriHub panic; it was dropped");
            Err("500 Internal Server Error")
        })
        .err()
        .unwrap_or("200 OK");
    let _ = stream.set_write_timeout(Some(Duration::from_millis(250)));
    let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
}

pub(super) fn read_request(
    mut read: impl FnMut(&mut [u8]) -> std::io::Result<usize>,
) -> std::result::Result<(String, Value), &'static str> {
    let mut data = Vec::new();
    let mut chunk = [0u8; 4096];
    let (path, start, wanted) = loop {
        let n = read(&mut chunk).map_err(|_| "408 Request Timeout")?;
        if n == 0 {
            return Err("400 Bad Request");
        }
        data.extend_from_slice(&chunk[..n]);
        if let Some(at) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            if at + 4 > MAX_HEAD {
                return Err("431 Request Header Fields Too Large");
            }
            let head = std::str::from_utf8(&data[..at]).map_err(|_| "400 Bad Request")?;
            let mut lines = head.split("\r\n");
            let mut request = lines.next().unwrap_or_default().split_whitespace();
            if request.next() != Some("POST") {
                return Err("405 Method Not Allowed");
            }
            let path = request.next().filter(|p| p.starts_with('/')).ok_or("400 Bad Request")?.to_owned();
            let mut length = None;
            for line in lines {
                let (name, value) = line.split_once(':').ok_or("400 Bad Request")?;
                let name = name.trim();
                if name.eq_ignore_ascii_case("origin") || name.eq_ignore_ascii_case("transfer-encoding") {
                    return Err("403 Forbidden");
                }
                if name.eq_ignore_ascii_case("host")
                    && !matches!(value.trim().split(':').next(), Some("127.0.0.1" | "localhost"))
                {
                    return Err("403 Forbidden");
                }
                if name.eq_ignore_ascii_case("content-length") {
                    if length.is_some() {
                        return Err("400 Bad Request");
                    }
                    length = Some(value.trim().parse::<usize>().map_err(|_| "400 Bad Request")?);
                }
            }
            let length = length.filter(|n| *n <= MAX_BODY).ok_or("413 Payload Too Large")?;
            break (path, at + 4, at + 4 + length);
        }
        if data.len() > MAX_HEAD {
            return Err("431 Request Header Fields Too Large");
        }
    };
    while data.len() < wanted {
        let n = read(&mut chunk).map_err(|_| "408 Request Timeout")?;
        if n == 0 {
            return Err("400 Bad Request");
        }
        data.extend_from_slice(&chunk[..n]);
    }
    let body = serde_json::from_slice(&data[start..wanted]).map_err(|_| "400 Bad Request")?;
    Ok((path, body))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    fn post(port: u16, body: &str) -> String {
        let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        write!(s, "POST / HTTP/1.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len())
            .unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        out
    }

    fn server() -> (Server, mpsc::Receiver<Value>) {
        let (tx, rx) = mpsc::channel();
        let server = Server::start(0, move |path, v| {
            assert_eq!(path, "/");
            if v.pointer("/auth/token").and_then(Value::as_str) != Some("secret") {
                return Err("403 Forbidden");
            }
            tx.send(v.clone()).unwrap();
            Ok(())
        })
        .unwrap();
        (server, rx)
    }

    #[test]
    fn a_message_with_the_token_arrives() {
        let (server, rx) = server();
        let answer = post(server.port(), r#"{"auth":{"token":"secret"},"player":{"state":{"health":50}}}"#);
        assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
        let body = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(body.pointer("/player/state/health").and_then(Value::as_i64), Some(50));
    }

    #[test]
    fn a_connection_that_cannot_be_accepted_does_not_end_the_listener() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let client = std::thread::spawn(move || post(port, "{}"));
        let failed = || Err(std::io::Error::other("too many open files"));
        let incoming = [failed(), failed()].into_iter().chain(listener.incoming().take(1));
        let (tx, rx) = mpsc::channel();
        serve(incoming, &AtomicBool::new(false), &move |_: &str, _: &Value| {
            tx.send(()).unwrap();
            Ok(())
        });
        assert!(rx.try_recv().is_ok(), "the message after the failures did not arrive");
        assert!(client.join().unwrap().starts_with("HTTP/1.1 200"));

        // While connections go on failing, the end of the server is not missed.
        let stop = AtomicBool::new(false);
        let mut asked = 0;
        let endless = std::iter::from_fn(|| {
            asked += 1;
            stop.store(asked == 2, Ordering::SeqCst);
            Some(failed())
        });
        serve(endless, &stop, &|_: &str, _: &Value| Ok(()));
        assert_eq!(asked, 2);
    }

    #[test]
    fn a_message_without_or_with_a_wrong_token_is_refused() {
        let (server, rx) = server();
        for body in [r#"{"player":{}}"#, r#"{"auth":{"token":"wrong"}}"#, r#"{"auth":{"token":""}}"#] {
            assert!(post(server.port(), body).starts_with("HTTP/1.1 403"));
        }
        assert!(post(server.port(), "not json").starts_with("HTTP/1.1 400"));
        assert!(rx.recv_timeout(Duration::from_millis(200)).is_err());
    }

    #[test]
    fn only_posts_of_a_sensible_size_are_read() {
        let (server, rx) = server();
        let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, server.port())).unwrap();
        write!(s, "GET / HTTP/1.1\r\n\r\n").unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        assert!(out.starts_with("HTTP/1.1 405"), "{out}");
        let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, server.port())).unwrap();
        write!(s, "POST / HTTP/1.1\r\nContent-Length: 99999999\r\n\r\n").unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        assert!(out.starts_with("HTTP/1.1 413"), "{out}");
        assert!(rx.recv_timeout(Duration::from_millis(100)).is_err());
    }

    #[test]
    fn a_panic_while_routing_one_message_leaves_the_listener_running() {
        let server = Server::start(0, |_, v| {
            if v.get("boom").is_some() {
                panic!("a message went wrong");
            }
            Ok(())
        })
        .unwrap();
        let answer = post(server.port(), r#"{"boom":1}"#);
        assert!(answer.starts_with("HTTP/1.1 500"), "{answer}");
        let answer = post(server.port(), "{}");
        assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    }

    #[test]
    fn dropping_the_server_frees_the_port() {
        let (server, _rx) = server();
        let port = server.port();
        drop(server);
        assert!(TcpListener::bind((Ipv4Addr::LOCALHOST, port)).is_ok());
    }
}
