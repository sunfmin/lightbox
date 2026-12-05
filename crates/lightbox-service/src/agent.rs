//! The LaunchAgent that keeps `lightbox serve` running (ADR 0002): written,
//! loaded and removed with `launchctl` in the person's Background domain,
//! `user/<UID>`, and read back for `doctor`. What it holds is
//! `lightbox_core::agent`'s.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};

use lightbox_core::agent::{self, LABEL};
use lightbox_core::{AgentReport, Answer};

/// How long a bootout may take to let the agent go before the bootstrap.
const GONE_WITHIN: Duration = Duration::from_secs(30);

/// How long the health check waits for `serve`.
const PROBE: Duration = Duration::from_secs(2);

/// The home directory: `HOME`.
fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
}

/// The agent's plist.
pub fn plist() -> PathBuf {
    home().join(agent::PLIST)
}

/// The person's Background domain, `user/<UID>`; none where `id` cannot say.
fn domain() -> Option<String> {
    let output = Command::new("id").arg("-u").output().ok()?;
    let uid = String::from_utf8(output.stdout).ok()?;
    let uid = uid.trim();
    (output.status.success() && !uid.is_empty()).then(|| format!("user/{uid}"))
}

/// `launchctl` with `args`; none where it does not run.
fn launchctl(args: &[&str]) -> Option<Output> {
    Command::new("launchctl").args(args).output().ok()
}

/// The agent, as launchctl names it in `domain`.
fn service(domain: &str) -> String {
    format!("{domain}/{LABEL}")
}

/// Whether launchd has `service` loaded.
fn loaded(service: &str) -> bool {
    launchctl(&["print", service]).is_some_and(|output| output.status.success())
}

/// Boots the agent out of `domain`, if it is there, and waits for it to go.
fn boot_out(domain: &str) {
    let service = service(domain);
    let _ = launchctl(&["bootout", &service]);
    let start = Instant::now();
    while loaded(&service) && start.elapsed() < GONE_WITHIN {
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Writes the plist that runs `program` with `args` and bootstraps it into
/// the Background domain, the agent booted out first: `url` is where it
/// answers once it runs.
pub fn install(program: &Path, args: &[String], url: String) -> Answer {
    let domain = match domain() {
        Some(domain) => domain,
        None => return Answer::install_failed("`id -u`", "it named no user id"),
    };
    let (plist, log) = (plist(), home().join(agent::LOG));
    let text = agent::plist(
        &program.to_string_lossy(),
        args,
        &log.to_string_lossy(),
        &home().to_string_lossy(),
    );
    let written = [plist.parent(), log.parent()]
        .into_iter()
        .flatten()
        .try_for_each(std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&plist, text));
    if let Err(error) = written {
        let what = format!("writing {}", plist.display());
        return Answer::install_failed(&what, &error.to_string());
    }
    boot_out(&domain);
    let path = plist.to_string_lossy().into_owned();
    match launchctl(&["bootstrap", &domain, &path]) {
        Some(output) if output.status.success() => Answer::Installed {
            label: LABEL.to_owned(),
            plist: path,
            installed: true,
            url: Some(url),
        },
        Some(output) => {
            let what = format!("launchctl bootstrap {domain} {path}");
            let why = String::from_utf8_lossy(&output.stderr);
            Answer::install_failed(&what, why.trim())
        }
        None => Answer::install_failed("launchctl bootstrap", "launchctl does not run"),
    }
}

/// Boots the agent out and removes its plist: nothing reloads it after a
/// reboot.
pub fn uninstall() -> Answer {
    if let Some(domain) = domain() {
        boot_out(&domain);
    }
    let plist = plist();
    match std::fs::remove_file(&plist) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            let what = format!("removing {}", plist.display());
            Answer::install_failed(&what, &error.to_string())
        }
        _ => Answer::Installed {
            label: LABEL.to_owned(),
            plist: plist.to_string_lossy().into_owned(),
            installed: false,
            url: None,
        },
    }
}

/// Whether `serve` answers its health check on loopback at `port`.
pub fn answers(port: u16) -> bool {
    let address = SocketAddr::from(([127, 0, 0, 1], port));
    let Ok(mut stream) = TcpStream::connect_timeout(&address, PROBE) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(PROBE));
    let _ = stream.set_write_timeout(Some(PROBE));
    let request = "GET /healthz HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n";
    if stream.write_all(request.as_bytes()).is_err() {
        return false;
    }
    let mut head = [0u8; 12];
    stream.read_exact(&mut head).is_ok() && head.starts_with(b"HTTP/1.1 200")
}

/// The agent's state: its plist, launchd's, and whether `serve` answers at
/// `port`, the port `serve` takes with no `--port`.
pub fn report(port: Option<u16>) -> AgentReport {
    let plist = plist();
    AgentReport {
        installed: plist.is_file(),
        plist: plist.to_string_lossy().into_owned(),
        loaded: domain().is_some_and(|domain| loaded(&service(&domain))),
        url: port.map(agent::url),
        answers: port.is_some_and(answers),
    }
}
