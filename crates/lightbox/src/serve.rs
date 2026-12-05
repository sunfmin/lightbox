//! `lightbox serve`: one loopback address for a person's browser and for
//! the commands. The runtime's server answers the commands, and the pages
//! are answered beside it, each on a loopback port of its own; the address
//! `serve` listens on hands each connection whole to one of them, by its
//! first request (`lightbox_core::is_page`). The runtime's server is left
//! as it is: `/healthz`, `/readyz` and the drain on SIGTERM are its own.

use std::io::{self, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::thread;
use std::time::Duration;

use agent_cli_runtime::Refusal;
use lightbox_core::Answer;
use lightbox_service as service;

use crate::{api, json, web};

/// Where `serve` listens: `listen`, else loopback at `port`, else at the
/// port `DEV_PORT_BASE` names; refused with none of them.
pub fn address(listen: Option<String>, port: Option<u16>) -> Result<SocketAddr, Answer> {
    let listen = match (listen, port) {
        (Some(listen), _) => listen,
        (None, Some(port)) => format!("127.0.0.1:{port}"),
        (None, None) => {
            let base = std::env::var("DEV_PORT_BASE").ok();
            match lightbox_core::port(base.as_deref()) {
                Some(port) => format!("127.0.0.1:{port}"),
                None => return Err(Answer::no_port(base.as_deref())),
            }
        }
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
    let commands = agent_cli_runtime::serve::Server::bind("127.0.0.1:0")?;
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
    // It returns once it is sent SIGTERM and has drained: the process ends.
    commands.run(&api(), move |request| service::handle(&process, request));
    Ok(())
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
