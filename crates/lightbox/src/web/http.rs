//! The pages' HTTP/1.1, spoken on the connection's own thread: each
//! request read, checked for loopback `Host`/`Origin` and same-site
//! `Sec-Fetch-Site` (refused 403 before reaching the handler), answered,
//! and written back in turn, the connection kept for the next unless it
//! asks to close, speaks HTTP/1.0, leaves unread body bytes, is draining,
//! or sits idle past [`IDLE_TIMEOUT`]. No pool stands between a connection
//! and its answer, so one kept open never holds back another (tiny_http's
//! pool did: a burst of kept connections left one queued until another
//! closed). A body is read by its `Content-Length`; one sent chunked,
//! which no page sends, ends the connection unanswered.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use super::{Answered, json_error};

/// The most bytes a request's line and headers may be.
const HEAD_LIMIT: u64 = 64 * 1024;

/// How long an idle keep-alive connection waits for its next request
/// before closing.
const IDLE_TIMEOUT: Duration = Duration::from_secs(15);

/// How long reading an active request's headers or body may block.
const READ_TIMEOUT: Duration = Duration::from_secs(30);

/// How often an idle keep-alive connection checks whether the server is
/// draining.
const POLL: Duration = Duration::from_millis(50);

/// How long closing a connection with unread body bytes waits for the peer
/// to finish reading the error response, and the most unread bytes read
/// during that linger, so a response is not lost to TCP RST (nor a client
/// writing a slightly oversized body cut off mid-write with EPIPE) while
/// never draining an unbounded body.
const CLOSE_LINGER: Duration = Duration::from_millis(200);
const CLOSE_DRAIN_CAP: usize = 2 * 1024 * 1024;

/// What a request's head says before its body.
pub struct Head {
    pub method: String,
    pub target: String,
    pub length: u64,
    /// Exactly one `Content-Type` header was sent and its media type is
    /// `application/json`.
    pub json: bool,
}

/// A parsed request head together with the connection framing and header
/// guard outcomes that stay inside `web::http`.
struct Parsed {
    head: Head,
    keep: bool,
    refused: Option<&'static str>,
}

/// Answers each request `client` sends with `answer` of its head and its
/// body, holding `initial` for the first request and calling `acquire` for
/// each subsequent request after its first byte arrives, until the client
/// closes, sits idle past [`IDLE_TIMEOUT`], `draining` is set, or a
/// request ends the connection.
pub fn converse<G>(
    client: TcpStream,
    draining: &AtomicBool,
    initial: G,
    acquire: impl Fn() -> G,
    answer: impl Fn(&Head, &mut dyn Read) -> Answered,
) {
    converse_with_idle(client, draining, IDLE_TIMEOUT, initial, acquire, answer);
}

/// As [`converse`], with an explicit keep-alive `idle` timeout.
fn converse_with_idle<G>(
    client: TcpStream,
    draining: &AtomicBool,
    idle: Duration,
    initial: G,
    acquire: impl Fn() -> G,
    answer: impl Fn(&Head, &mut dyn Read) -> Answered,
) {
    let Ok(mut writer) = client.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(client);
    let mut active = Some(initial);
    loop {
        if active.is_none() {
            if !begun(&mut reader, draining, idle) {
                return;
            }
            active = Some(acquire());
        }
        if reader
            .get_ref()
            .set_read_timeout(Some(READ_TIMEOUT))
            .is_err()
        {
            return;
        }
        let Some(parsed) = read_head(&mut reader) else {
            return;
        };
        let mut body = (&mut reader).take(parsed.head.length);
        let (status, content_type, mut bytes) = match parsed.refused {
            Some(message) => json_error(403, message),
            None => answer(&parsed.head, &mut body),
        };
        let unread = body.limit() > 0;
        let keep = parsed.keep && !unread && !draining.load(Ordering::SeqCst);
        let close = if keep { "" } else { "Connection: close\r\n" };
        let mut response = format!(
            "HTTP/1.1 {status} {}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n{close}\r\n",
            reason(status),
            bytes.len()
        )
        .into_bytes();
        if parsed.head.method == "HEAD" {
            bytes.clear();
        }
        response.extend(bytes);
        let wrote = writer.write_all(&response).is_ok();
        if !wrote || !keep {
            if wrote && unread {
                linger_close(&writer, &mut reader);
            }
            return;
        }
        drop(active.take());
    }
}

/// Whether another request has begun on `reader` before `idle` elapses,
/// `draining` is set, or the client closes the connection.
fn begun(reader: &mut BufReader<TcpStream>, draining: &AtomicBool, idle: Duration) -> bool {
    let deadline = Instant::now() + idle;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() || draining.load(Ordering::SeqCst) {
            return false;
        }
        if reader
            .get_ref()
            .set_read_timeout(Some(left.min(POLL)))
            .is_err()
        {
            return false;
        }
        match reader.fill_buf() {
            Ok(bytes) => return !bytes.is_empty(),
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) => {}
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return false,
        }
    }
}

/// Closes the writing half so the client receives the error response, then
/// drains at most [`CLOSE_DRAIN_CAP`] unread bytes within [`CLOSE_LINGER`]
/// so a client reading the response does not lose it to a TCP reset while
/// never blocking on an unbounded body.
fn linger_close(writer: &TcpStream, reader: &mut BufReader<TcpStream>) {
    let _ = writer.shutdown(Shutdown::Write);
    let deadline = Instant::now() + CLOSE_LINGER;
    let mut scratch = [0u8; 4096];
    let mut drained = 0usize;
    while drained < CLOSE_DRAIN_CAP {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() || reader.get_ref().set_read_timeout(Some(left)).is_err() {
            return;
        }
        match reader.read(&mut scratch) {
            Ok(0) => return,
            Ok(read) => drained += read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return,
        }
    }
}

/// The next request's head; none once the client closed or sent a head
/// that is not HTTP/1.x, is past `HEAD_LIMIT`, duplicates `Content-Length`,
/// or has a chunked body.
fn read_head(reader: &mut BufReader<TcpStream>) -> Option<Parsed> {
    let mut limited = (&mut *reader).take(HEAD_LIMIT);
    let mut line = String::new();
    limited.read_line(&mut line).ok()?;
    let mut words = line.split_whitespace();
    let (method, target, version) = (
        words.next()?.to_owned(),
        words.next()?.to_owned(),
        words.next()?,
    );
    if version != "HTTP/1.1" && version != "HTTP/1.0" {
        return None;
    }
    let mut keep = version == "HTTP/1.1";
    let (mut length, mut has_length) = (0u64, false);
    let (mut hosts, mut host_ok) = (0usize, true);
    let (mut origin_ok, mut cross_site) = (true, false);
    let (mut content_types, mut json) = (0usize, true);
    loop {
        line.clear();
        if limited.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let Some((name, value)) = line.split_once(':') else {
            return line.trim().is_empty().then_some(Parsed {
                head: Head {
                    method,
                    target,
                    length,
                    json: content_types == 1 && json,
                },
                keep,
                refused: lightbox_core::view::refused_headers(
                    hosts == 1 && host_ok,
                    cross_site,
                    origin_ok,
                ),
            });
        };
        let value = value.trim();
        match name.to_ascii_lowercase().as_str() {
            "content-length" => {
                if has_length {
                    return None;
                }
                length = value.parse().ok()?;
                has_length = true;
            }
            "transfer-encoding" => return None,
            "connection" if value.to_ascii_lowercase().contains("close") => keep = false,
            "host" => {
                hosts += 1;
                host_ok &= lightbox_core::view::is_loopback_host(value);
            }
            "origin" => origin_ok &= lightbox_core::view::is_loopback_origin(value),
            "sec-fetch-site" => cross_site |= lightbox_core::view::is_cross_site(value),
            "content-type" => {
                content_types += 1;
                json &= lightbox_core::view::is_json(value);
            }
            _ => {}
        }
    }
}

/// The reason phrase of `status`.
fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        415 => "Unsupported Media Type",
        500 => "Internal Server Error",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    use super::converse_with_idle;

    /// An idle keep-alive connection closes once its idle timeout elapses,
    /// without keeping the request's active counter raised while idle.
    #[test]
    fn idle_keep_alive_connection_times_out_and_releases_active_guard() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let draining = Arc::new(AtomicBool::new(false));
        let active = Arc::new(AtomicUsize::new(0));
        struct Guard(Arc<AtomicUsize>);
        impl Drop for Guard {
            fn drop(&mut self) {
                self.0.fetch_sub(1, Ordering::SeqCst);
            }
        }
        let server_draining = Arc::clone(&draining);
        let server_active = Arc::clone(&active);
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            server_active.fetch_add(1, Ordering::SeqCst);
            let initial = Guard(Arc::clone(&server_active));
            let acquire = || {
                server_active.fetch_add(1, Ordering::SeqCst);
                Guard(Arc::clone(&server_active))
            };
            converse_with_idle(
                stream,
                &server_draining,
                Duration::from_millis(80),
                initial,
                acquire,
                |_, _| (200, "text/plain", b"ok".to_vec()),
            );
        });

        let mut client = TcpStream::connect(addr).unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        client
            .write_all(b"GET / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
            .unwrap();
        let mut first = [0u8; 256];
        let n = client.read(&mut first).unwrap();
        assert!(String::from_utf8_lossy(&first[..n]).starts_with("HTTP/1.1 200 OK\r\n"));
        // Idle between requests: the active guard is released immediately.
        std::thread::sleep(Duration::from_millis(20));
        assert_eq!(active.load(Ordering::SeqCst), 0);

        // Staying silent past the idle timeout closes the connection.
        let started = Instant::now();
        let mut rest = Vec::new();
        client.read_to_end(&mut rest).unwrap();
        assert!(rest.is_empty());
        assert!(started.elapsed() < Duration::from_secs(2));
        server.join().unwrap();
        assert_eq!(active.load(Ordering::SeqCst), 0);
    }

    /// Leaving unread body bytes (as on a 413) responds promptly and closes
    /// without draining an unbounded `Content-Length`.
    #[test]
    fn unread_body_closes_promptly_without_draining_unbounded_length() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let draining = Arc::new(AtomicBool::new(false));
        let server_draining = Arc::clone(&draining);
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            converse_with_idle(
                stream,
                &server_draining,
                Duration::from_secs(5),
                (),
                || (),
                |_, _| {
                    (
                        413,
                        "application/json",
                        br#"{"error":"too large"}"#.to_vec(),
                    )
                },
            );
        });

        let mut client = TcpStream::connect(addr).unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        // Advertise 100 MiB, send zero body bytes, and keep the write side open.
        let req = "POST /api/submit HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: 104857600\r\n\r\n";
        client.write_all(req.as_bytes()).unwrap();
        let started = Instant::now();
        let mut response = Vec::new();
        client.read_to_end(&mut response).unwrap();
        let response = String::from_utf8(response).unwrap();
        assert!(
            response.starts_with("HTTP/1.1 413 Payload Too Large\r\n"),
            "{response}"
        );
        assert!(response.contains("Connection: close\r\n"), "{response}");
        assert!(started.elapsed() < Duration::from_secs(1));
        drop(client);
        server.join().unwrap();
    }
}
