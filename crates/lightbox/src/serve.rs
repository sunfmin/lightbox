//! `lightbox serve`: one loopback address for a person's browser and for
//! the commands. The runtime's server answers the commands, on a loopback
//! port of its own; the address `serve` listens on hands each connection
//! whole to it, or answers it as the pages on the connection's own thread,
//! by its first request (`lightbox_core::is_page`). Both pages and commands
//! validate loopback `Host`, reject cross-site `Sec-Fetch-Site` and
//! non-loopback `Origin`, and enforce `Content-Type`, and both drain active
//! requests on SIGTERM up to `DRAIN`.
//!
//! An upgrade reaches it without a person (ADR 0008): it watches the
//! binary it was started from, and once that is replaced it sends itself
//! SIGTERM, drains and exits, and launchd starts the new one. Meanwhile a
//! command from a newer client is refused, never answered by older rules.

use std::io::{self, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use agent_cli_runtime::Refusal;
use agent_cli_runtime::serve::{Authenticator, Headers};
use lightbox_core::view::{
    BodyKind, body_kind, command_accepts, is_cross_site, is_loopback_host, is_loopback_origin,
    refused_headers,
};
use lightbox_core::{Answer, NOTICED, VERSION_HEADER};
use lightbox_service as service;

use crate::{api, json, web};

/// How often the front listener's wake thread and initial peek check
/// whether the server is draining.
const POLL: Duration = Duration::from_millis(50);

/// How long an initial connection may take to send its first request line
/// before the relay drops it.
const HEAD_TIMEOUT: Duration = Duration::from_secs(10);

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
/// commands with `process`'s store until it is sent SIGTERM, draining both
/// active command and page requests up to `DRAIN`.
pub fn serve(process: service::Process, address: SocketAddr) -> Result<(), Answer> {
    let failed = |error: io::Error| Refusal::ListenFailed {
        listen: address.to_string(),
        message: error.to_string(),
    };
    let front = TcpListener::bind(address).map_err(failed)?;
    let front_addr = front.local_addr().map_err(failed)?;
    // On loopback, as `bind` would: guarded to validate Host/Origin/CSRF/
    // Content-Type and read each client's release.
    let commands = agent_cli_runtime::serve::Server::guarded("127.0.0.1:0", Releases)?;
    let process = process.serving();
    let draining = Arc::new(AtomicBool::new(false));
    let active = Arc::new(AtomicUsize::new(0));
    let handler =
        signal_hook::flag::register(signal_hook::consts::SIGTERM, Arc::clone(&draining)).ok();
    let to = Relay {
        commands: commands.address(),
        pages: process.clone(),
        draining: Arc::clone(&draining),
        active: Arc::clone(&active),
    };
    let serving = format!("http://{front_addr}");
    let _ = write!(
        io::stdout().lock(),
        "{}",
        json(&Answer::Serving { serving })
    );
    let accept_draining = Arc::clone(&draining);
    let accepting = thread::spawn(move || {
        while !accept_draining.load(Ordering::SeqCst) {
            let Ok((client, _)) = front.accept() else {
                thread::sleep(POLL);
                continue;
            };
            if accept_draining.load(Ordering::SeqCst) {
                break;
            }
            let to = to.clone();
            let guard = Active::one(&to.active);
            thread::spawn(move || to.relay(client, guard));
        }
        // `front` drops here, so new connections are refused while draining.
    });
    watch();
    // Returns once sent SIGTERM and commands have drained.
    let handle_process = process.clone();
    commands.run_streams_as(&api(), move |call, request, input, events| {
        if !command_accepts(&call.path, call.identity.body) {
            return Answer::from(Refusal::BadRequest {
                message: format!("Content-Type is not accepted at {}", call.path),
            });
        }
        lightbox_core::outdated(call.identity.version.as_deref())
            .unwrap_or_else(|| service::handle(&handle_process, request, input, events))
    });
    // Wake `front.accept()`, close the listener, and drain active page requests.
    draining.store(true, Ordering::SeqCst);
    let _ = TcpStream::connect_timeout(&front_addr, POLL);
    let _ = accepting.join();
    if let Some(handler) = handler {
        signal_hook::low_level::unregister(handler);
    }
    let deadline = Instant::now() + agent_cli_runtime::serve::DRAIN;
    while active.load(Ordering::SeqCst) > 0 && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    process.stop();
    Ok(())
}

/// One in-flight request counted while this guard lives.
struct Active(Arc<AtomicUsize>);

impl Active {
    fn one(count: &Arc<AtomicUsize>) -> Active {
        count.fetch_add(1, Ordering::SeqCst);
        Active(Arc::clone(count))
    }
}

impl Drop for Active {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// What the commands' server reads from an authenticated caller's headers:
/// its release (`VERSION_HEADER`) and its body media type.
struct Caller {
    version: Option<String>,
    body: BodyKind,
}

/// Validates loopback `Host`, rejects cross-site `Sec-Fetch-Site` and
/// non-loopback `Origin`, enforces `Content-Type`, and reads the caller's
/// release from `VERSION_HEADER`.
struct Releases;

impl Authenticator for Releases {
    type Identity = Caller;

    fn open(&self) -> &[&str] {
        &[]
    }

    fn anyone(&self) -> Caller {
        Caller {
            version: None,
            body: BodyKind::Json,
        }
    }

    fn authenticate(&self, headers: &Headers<'_>) -> Result<Caller, Refusal> {
        let host_ok = headers.get("Host").is_some_and(is_loopback_host);
        let cross_site = headers.get("Sec-Fetch-Site").is_some_and(is_cross_site);
        let origin_ok = !headers
            .get("Origin")
            .is_some_and(|origin| !is_loopback_origin(origin));
        if let Some(message) = refused_headers(host_ok, cross_site, origin_ok) {
            return Err(Refusal::Forbidden {
                message: String::from(message),
            });
        }
        let body = headers
            .get("Content-Type")
            .and_then(body_kind)
            .ok_or_else(|| Refusal::BadRequest {
                message: String::from("Content-Type must be application/json"),
            })?;
        Ok(Caller {
            version: headers.get(VERSION_HEADER).map(str::to_owned),
            body,
        })
    }
}

/// Watches, every `NOTICED` seconds, the binary this process was started
/// from, by the path it was started by (a Homebrew link moves to the new
/// version); once it is replaced or gone, logs so, one JSON line on
/// stderr, and sends this process SIGTERM, which `serve` drains on before
/// exiting. Nothing is watched where the binary cannot be found.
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
                let line = serde_json::json!({ "replaced": program, "draining": true });
                let _ = writeln!(io::stderr().lock(), "{line}");
                let _ = signal_hook::low_level::raise(signal_hook::consts::SIGTERM);
                return;
            }
        }
    });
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

/// Where a connection is handed: the commands' server, or the pages,
/// answered from this store.
#[derive(Clone)]
struct Relay {
    commands: SocketAddr,
    pages: service::Process,
    draining: Arc<AtomicBool>,
    active: Arc<AtomicUsize>,
}

impl Relay {
    /// Answers `client` as the pages if its first request is a page's;
    /// else hands it whole to the commands' server, each way's bytes
    /// copied until that way ends.
    fn relay(self, client: TcpStream, guard: Active) {
        let first = head(&client, &self.draining);
        if first.is_empty() {
            return;
        }
        if lightbox_core::is_page(&first) {
            let active = Arc::clone(&self.active);
            return web::converse(&self.pages, client, &self.draining, guard, move || {
                Active::one(&active)
            });
        }
        // `head`'s short read timeout is the socket's, shared by every
        // clone: left on, the copy below would end at the first pause in
        // the client's sending and the server read the body as cut short:
        // empty under load. The relay waits as long as the client sends.
        if client.set_read_timeout(None).is_err() {
            return;
        }
        let Ok(server) = TcpStream::connect(self.commands) else {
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
        // The server has closed: nothing more the client sends is read, so
        // both halves close, and the upload half ends even for a client
        // that keeps its connection open in silence.
        let _ = client.shutdown(Shutdown::Both);
        // Response has been written to the client; release the drain guard
        // before waiting for the client's upload half to close.
        drop(guard);
        let _ = up.join();
    }
}

/// The first bytes `client` sent, enough for a request's method and the
/// start of its path, read without taking them: at most 64, or up to the
/// end of its first line; none from a client silent past `HEAD_TIMEOUT` or
/// while `draining` is set before any byte arrives.
fn head(client: &TcpStream, draining: &AtomicBool) -> Vec<u8> {
    let mut buffer = [0u8; 64];
    let _ = client.set_read_timeout(Some(POLL));
    let deadline = Instant::now() + HEAD_TIMEOUT;
    let mut head = Vec::new();
    while Instant::now() < deadline {
        match client.peek(&mut buffer) {
            Ok(0) => break,
            Ok(read) => {
                head = buffer[..read].to_vec();
                if read == buffer.len() || head.contains(&b'\n') {
                    break;
                }
                thread::sleep(Duration::from_millis(1));
            }
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                if head.is_empty() && draining.load(Ordering::SeqCst) {
                    break;
                }
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
    head
}
