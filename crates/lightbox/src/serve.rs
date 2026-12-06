//! `lightbox serve`: one loopback address for a person's browser and for
//! the commands. The runtime's server answers the commands, and the pages
//! are answered beside it, each on a loopback port of its own; the address
//! `serve` listens on hands each connection whole to one of them, by its
//! first request (`lightbox_core::is_page`). The runtime's server is left
//! as it is: `/healthz`, `/readyz` and the drain on SIGTERM are its own.
//!
//! An upgrade reaches it without a person (ADR 0008): it watches the
//! binary it was started from, and once that is replaced it sends itself
//! SIGTERM, drains and exits, and launchd starts the new one. Meanwhile a
//! command from a newer client is refused, never answered by older rules.

use std::io::{self, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::thread;
use std::time::{Duration, SystemTime};

use agent_cli_runtime::Refusal;
use agent_cli_runtime::serve::{Authenticator, Headers};
use lightbox_core::{Answer, NOTICED, VERSION_HEADER};
use lightbox_service as service;

use crate::{api, json, web};

/// Where `serve` listens: `listen`, else loopback at `port`, else at the
/// port `DEV_PORT_BASE` names; refused with none of them.
pub fn address(listen: Option<String>, port: Option<u16>) -> Result<SocketAddr, Answer> {
    let listen = match (listen, port) {
        (Some(listen), _) => listen,
        (None, Some(port)) => format!("127.0.0.1:{port}"),
        (None, None) => format!("127.0.0.1:{}", crate::default_port()?),
    };
    Ok(agent_cli_runtime::listen(&listen, false)?)
}

/// Listens on `address`, prints where, and serves the pages and the
/// commands with `process`'s store until it is sent SIGTERM.
pub fn serve(process: service::Process, address: SocketAddr) -> Result<(), Answer> {
    let failed = |error: io::Error| Refusal::ListenFailed {
        listen: address.to_string(),
        message: error.to_string(),
    };
    let front = TcpListener::bind(address).map_err(failed)?;
    // On loopback, as `bind` would: guarded only to read each client's
    // release.
    let commands = agent_cli_runtime::serve::Server::guarded("127.0.0.1:0", Releases)?;
    let pages =
        tiny_http::Server::http("127.0.0.1:0").map_err(|error| failed(io::Error::other(error)))?;
    let to = Relay {
        commands: commands.address(),
        pages: pages
            .server_addr()
            .to_ip()
            .ok_or_else(|| failed(io::Error::other("no IP")))?,
    };
    let serving = format!("http://{}", front.local_addr().map_err(failed)?);
    let _ = write!(
        io::stdout().lock(),
        "{}",
        json(&Answer::Serving { serving })
    );
    let browsing = process.clone();
    thread::spawn(move || {
        for request in pages.incoming_requests() {
            let process = browsing.clone();
            thread::spawn(move || web::answer(&process, request));
        }
    });
    thread::spawn(move || {
        for client in front.incoming().flatten() {
            thread::spawn(move || to.relay(client));
        }
    });
    watch();
    // It returns once it is sent SIGTERM and has drained: the process ends.
    commands.run_as(&api(), move |call, request| {
        lightbox_core::outdated(call.identity.as_deref())
            .unwrap_or_else(|| service::handle(&process, request))
    });
    Ok(())
}

/// What the commands' server knows of a caller: the release it names in
/// `VERSION_HEADER`, none for a client that names none. Every caller on
/// loopback is let in, as the runtime's `Loopback` lets them.
struct Releases;

impl Authenticator for Releases {
    type Identity = Option<String>;

    fn open(&self) -> &[&str] {
        &[]
    }

    fn anyone(&self) -> Option<String> {
        None
    }

    fn authenticate(&self, headers: &Headers<'_>) -> Result<Option<String>, Refusal> {
        Ok(headers.get(VERSION_HEADER).map(str::to_owned))
    }
}

/// Watches, every `NOTICED` seconds, the binary this process was started
/// from, by the path it was started by (a Homebrew link moves to the new
/// version); once it is replaced or gone, sends this process SIGTERM, which
/// the commands' server drains on before `serve` returns. Nothing is
/// watched where the binary cannot be found.
fn watch() {
    let Ok(program) = std::env::current_exe() else {
        return;
    };
    let Some(started) = identity(&program) else {
        return;
    };
    thread::spawn(move || {
        loop {
            thread::sleep(Duration::from_secs(NOTICED));
            if identity(&program) != Some(started) {
                break;
            }
        }
        replaced(&program);
    });
}

/// Logs that `program` was replaced, one JSON line on stderr, and sends
/// this process SIGTERM.
fn replaced(program: &Path) {
    let line = serde_json::json!({ "replaced": program.to_string_lossy(), "draining": true });
    let _ = writeln!(io::stderr().lock(), "{line}");
    let _ = signal_hook::low_level::raise(signal_hook::consts::SIGTERM);
}

/// What tells one file at `path` from another put there: its size, when
/// it was written, and its inode; none where it is not there.
fn identity(path: &Path) -> Option<(u64, Option<SystemTime>, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.len(), meta.modified().ok(), inode(&meta)))
}

/// The file's inode and device, as one number to compare.
#[cfg(unix)]
fn inode(meta: &std::fs::Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    meta.ino() ^ meta.dev().rotate_left(32)
}

/// No inode to read: its size and time tell it.
#[cfg(not(unix))]
fn inode(_: &std::fs::Metadata) -> u64 {
    0
}

/// Where a connection is handed: the commands' server, or the pages'.
#[derive(Clone, Copy)]
struct Relay {
    commands: SocketAddr,
    pages: SocketAddr,
}

impl Relay {
    /// Hands `client` whole to the server its first request is for, each
    /// way's bytes copied until that way ends.
    fn relay(self, client: TcpStream) {
        let to = if lightbox_core::is_page(&head(&client)) {
            self.pages
        } else {
            self.commands
        };
        let Ok(server) = TcpStream::connect(to) else {
            return;
        };
        let (Ok(mut from_client), Ok(mut to_server)) = (client.try_clone(), server.try_clone())
        else {
            return;
        };
        let up = thread::spawn(move || {
            let _ = io::copy(&mut from_client, &mut to_server);
            let _ = to_server.shutdown(Shutdown::Write);
        });
        let (mut server, mut client) = (server, client);
        let _ = io::copy(&mut server, &mut client);
        let _ = client.shutdown(Shutdown::Write);
        let _ = up.join();
    }
}

/// The first bytes `client` sent, enough for a request's method and the
/// start of its path, read without taking them: at most 64, or up to the
/// end of its first line; none from a client silent for ten seconds.
fn head(client: &TcpStream) -> Vec<u8> {
    let mut buffer = [0u8; 64];
    let _ = client.set_read_timeout(Some(Duration::from_secs(10)));
    let mut head = Vec::new();
    // A first line comes in parts at most so many times, a millisecond apart.
    for _ in 0..10_000 {
        match client.peek(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(read) => {
                head = buffer[..read].to_vec();
                if read == buffer.len() || head.contains(&b'\n') {
                    break;
                }
                thread::sleep(Duration::from_millis(1));
            }
        }
    }
    let _ = client.set_read_timeout(None);
    head
}
