//! The pages' HTTP/1.1, spoken on the connection's own thread: each
//! request read, answered, and written back in turn, the connection kept
//! for the next unless it asks to close or speaks HTTP/1.0. No pool stands
//! between a connection and its answer, so one kept open never holds back
//! another (tiny_http's pool did: a burst of kept connections left one
//! queued until another closed). A body is read by its `Content-Length`;
//! one sent chunked, which no page sends, ends the connection unanswered.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::TcpStream;

use super::Answered;

/// The most bytes a request's line and headers may be.
const HEAD_LIMIT: u64 = 64 * 1024;

/// Answers each request `client` sends with `answer` of its method, its
/// target and its body, until the client closes or a request ends the
/// connection.
pub fn converse(client: TcpStream, answer: impl Fn(&str, &str, &mut dyn Read) -> Answered) {
    let Ok(mut writer) = client.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(client);
    while let Some((method, target, length, keep)) = read_head(&mut reader) {
        let mut body = (&mut reader).take(length);
        let (status, content_type, mut bytes) = answer(&method, &target, &mut body);
        // What the answer left of the body is read past, to the next request.
        let keep = keep && io::copy(&mut body, &mut io::sink()).is_ok();
        let close = if keep { "" } else { "Connection: close\r\n" };
        let location = match status {
            302 => format!("Location: {}\r\n", String::from_utf8_lossy(&bytes)),
            _ => String::new(),
        };
        let mut head = format!(
            "HTTP/1.1 {status} \r\nContent-Type: {content_type}\r\n{location}Content-Length: {}\r\n{close}\r\n",
            bytes.len()
        )
        .into_bytes();
        if method == "HEAD" {
            bytes.clear();
        }
        head.extend(bytes);
        if writer.write_all(&head).is_err() || !keep {
            return;
        }
    }
}

/// The next request's method, target, body length and whether the
/// connection is kept after it; none once the client closed or sent a
/// head that is not HTTP's, is past `HEAD_LIMIT` or has a chunked body.
fn read_head(reader: &mut BufReader<TcpStream>) -> Option<(String, String, u64, bool)> {
    let mut limited = (&mut *reader).take(HEAD_LIMIT);
    let mut line = String::new();
    limited.read_line(&mut line).ok()?;
    let mut words = line.split_whitespace();
    let (method, target) = (words.next()?.to_owned(), words.next()?.to_owned());
    let (mut length, mut keep) = (0, words.next()? == "HTTP/1.1");
    loop {
        line.clear();
        if limited.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let Some((name, value)) = line.split_once(':') else {
            return line
                .trim()
                .is_empty()
                .then_some((method, target, length, keep));
        };
        let value = value.trim();
        match name.to_ascii_lowercase().as_str() {
            "content-length" => length = value.parse().ok()?,
            "transfer-encoding" => return None,
            "connection" if value.eq_ignore_ascii_case("close") => keep = false,
            _ => {}
        }
    }
}
