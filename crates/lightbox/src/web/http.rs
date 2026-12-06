//! The pages' HTTP/1.1, spoken on the connection's own thread: each
//! request read, answered, and written back in turn, the connection kept
//! for the next unless it asks to close or speaks HTTP/1.0. No pool stands
//! between a connection and its answer, so one kept open never holds back
//! another (tiny_http's pool did: a burst of kept connections left one
//! queued until another closed).

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::TcpStream;

use super::Answered;

/// The most bytes a request's line and headers may be.
const HEAD_LIMIT: u64 = 64 * 1024;

/// What a request's line and headers say.
struct Head {
    method: String,
    target: String,
    /// Its body's bytes, by `Content-Length`; none without one.
    length: u64,
    /// It sent `Transfer-Encoding`, a body of no length told.
    unmeasured: bool,
    /// It asked for `100 Continue` before it sends its body.
    continues: bool,
    /// The connection is kept for another request after it.
    keep: bool,
}

/// Answers each request `client` sends with `answer` of its method, its
/// target and its body, until the client closes or a request ends the
/// connection.
pub fn converse(client: TcpStream, answer: impl Fn(&str, &str, &mut dyn Read) -> Answered) {
    let Ok(mut writer) = client.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(client);
    while let Some(head) = read_head(&mut reader) {
        if head.unmeasured {
            let said = b"a body needs its Content-Length";
            let _ = respond(
                &mut writer,
                &head,
                false,
                (411, "text/plain", said.to_vec()),
            );
            return;
        }
        if head.continues && head.length > 0 {
            let _ = writer.write_all(b"HTTP/1.1 100 Continue\r\n\r\n");
        }
        let mut body = (&mut reader).take(head.length);
        let answered = answer(&head.method, &head.target, &mut body);
        // What the answer left of the body is read past, to the next request.
        let whole = io::copy(&mut body, &mut io::sink()).is_ok();
        let keep = head.keep && whole;
        if respond(&mut writer, &head, keep, answered).is_err() || !keep {
            return;
        }
    }
}

/// The next request's line and headers; none once the client closed or
/// sent a head that is not HTTP's or is past `HEAD_LIMIT`.
fn read_head(reader: &mut BufReader<TcpStream>) -> Option<Head> {
    let mut limited = (&mut *reader).take(HEAD_LIMIT);
    let mut line = String::new();
    limited.read_line(&mut line).ok()?;
    let mut words = line.split_whitespace();
    let (method, target, version) = (words.next()?, words.next()?, words.next()?);
    let mut head = Head {
        method: method.to_owned(),
        target: target.to_owned(),
        length: 0,
        unmeasured: false,
        continues: false,
        keep: version == "HTTP/1.1",
    };
    loop {
        line.clear();
        if limited.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let line = line.trim_end();
        if line.is_empty() {
            return Some(head);
        }
        let (name, value) = line.split_once(':')?;
        let value = value.trim();
        match name.to_ascii_lowercase().as_str() {
            "content-length" => head.length = value.parse().ok()?,
            "transfer-encoding" => head.unmeasured = true,
            "expect" => head.continues = value.eq_ignore_ascii_case("100-continue"),
            "connection" if value.eq_ignore_ascii_case("close") => head.keep = false,
            _ => {}
        }
    }
}

/// Writes `answered` for `head`, its body left out for a `HEAD`, saying
/// the connection closes unless `keep`.
fn respond(
    writer: &mut TcpStream,
    head: &Head,
    keep: bool,
    (status, content_type, body): Answered,
) -> io::Result<()> {
    let close = if keep { "" } else { "Connection: close\r\n" };
    let mut bytes = format!(
        "HTTP/1.1 {status} \r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n{close}\r\n",
        body.len()
    )
    .into_bytes();
    if head.method != "HEAD" {
        bytes.extend(body);
    }
    writer.write_all(&bytes)
}
