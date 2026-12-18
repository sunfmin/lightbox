//! The LaunchAgent that keeps `lightbox serve` running (ADR 0002).
//! Given the binary, store and port, [`install`] writes the command
//! launchd runs and returns its address. [`uninstall`] removes the agent.
//! [`answers`] checks a running server and `report` reads the installed
//! agent for `doctor`.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};

use lightbox_core::agent::{self, LABEL, TRACKER};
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
fn plist() -> PathBuf {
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

/// Installs or reloads the Background agent that runs `program` to serve
/// `db` on `port`. Both paths are absolute since launchd starts in HOME.
pub fn install(program: &Path, db: &Path, port: u16) -> Answer {
    let args = [
        String::from("serve"),
        String::from("--port"),
        port.to_string(),
        String::from("--db"),
        db.to_string_lossy().into_owned(),
    ];
    let path_env = std::env::var("PATH").unwrap_or_default();
    if found(&path_env, "launchctl").is_none() {
        return Answer::install_failed("launchctl bootstrap", "launchctl does not run");
    }
    let domain = match domain() {
        Some(domain) => domain,
        None => return Answer::install_failed("`id -u`", "it named no user id"),
    };
    let (plist, log) = (plist(), home().join(agent::LOG));
    let existed = plist.exists();
    let text = agent::plist(
        &program.to_string_lossy(),
        &args,
        &log.to_string_lossy(),
        &home().to_string_lossy(),
        &path_env,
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
            url: Some(agent::url(port)),
        },
        failed => {
            if !existed {
                let _ = std::fs::remove_file(&plist);
            }
            match failed {
                Some(output) => {
                    let what = format!("launchctl bootstrap {domain} {path}");
                    let why = String::from_utf8_lossy(&output.stderr);
                    Answer::install_failed(&what, why.trim())
                }
                None => Answer::install_failed("launchctl bootstrap", "launchctl does not run"),
            }
        }
    }
}

/// Boots the agent out and removes its plist: nothing reloads it after a
/// reboot.
pub fn uninstall() -> Answer {
    if let Some(domain) = domain() {
        boot_out(&domain);
    }
    removed(&plist())
}

/// `uninstall`'s answer once `plist` is removed: not installed, a plist
/// already gone among it; refused when it is there and stays.
fn removed(plist: &Path) -> Answer {
    match std::fs::remove_file(plist) {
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
    let Some(mut stream) = get(port, "/healthz") else {
        return false;
    };
    let mut head = [0u8; 12];
    stream.read_exact(&mut head).is_ok() && head.starts_with(b"HTTP/1.1 200")
}

/// The release `serve` on loopback at `port` runs, as it answers
/// `/api/version`; none where it answers none.
fn version(port: u16) -> Option<String> {
    let mut answer = Vec::new();
    get(port, "/api/version")?.read_to_end(&mut answer).ok()?;
    let at = answer.windows(4).position(|end| end == b"\r\n\r\n")?;
    let body: serde_json::Value = serde_json::from_slice(answer.get(at + 4..)?).ok()?;
    body["version"].as_str().map(str::to_owned)
}

/// A connection to loopback at `port` that sent `GET path`, to read its
/// answer from, each way bounded by the probe's wait; none where nothing
/// takes it.
fn get(port: u16, path: &str) -> Option<TcpStream> {
    let address = SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = TcpStream::connect_timeout(&address, PROBE).ok()?;
    let _ = stream.set_read_timeout(Some(PROBE));
    let _ = stream.set_write_timeout(Some(PROBE));
    let request = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).ok()?;
    Some(stream)
}

/// The agent's state: its plist, launchd's, whether `serve` answers at the
/// port its plist gives it, else at `port`, the port `serve` takes with no
/// `--port`, and which release, and where the plist's `PATH` finds
/// `factorium`.
pub(crate) fn report(port: Option<u16>) -> AgentReport {
    let plist = plist();
    let read = read(&plist).unwrap_or_default();
    let arguments = read["ProgramArguments"].as_array().into_iter().flatten();
    let arguments: Vec<&str> = arguments.filter_map(serde_json::Value::as_str).collect();
    let port = agent::port(&arguments).or(port);
    let path = read["EnvironmentVariables"]["PATH"].as_str();
    let answers = port.is_some_and(answers);
    AgentReport {
        installed: plist.is_file(),
        loaded: domain().is_some_and(|domain| loaded(&service(&domain))),
        url: port.map(agent::url),
        answers,
        version: port.filter(|_| answers).and_then(version),
        factorium: path.and_then(|path| found(path, TRACKER)),
        plist: plist.to_string_lossy().into_owned(),
    }
}

/// The plist at `plist`, as launchd reads it (`plutil`, so a plist edited
/// by hand reads too); none where it cannot be read.
fn read(plist: &Path) -> Option<serde_json::Value> {
    let output = Command::new("plutil")
        .args(["-convert", "json", "-o", "-"])
        .arg(plist)
        .output()
        .ok()
        .filter(|output| output.status.success())?;
    serde_json::from_slice(&output.stdout).ok()
}

/// The executable file `program` that `path` finds first, as a shell
/// looks it up.
fn found(path: &str, program: &str) -> Option<String> {
    std::env::split_paths(path)
        .map(|dir| dir.join(program))
        .find(|file| executable(file))
        .map(|file| file.to_string_lossy().into_owned())
}

/// Whether `file` is a file this user may run.
#[cfg(unix)]
fn executable(file: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(file)
        .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

/// Whether `file` is a file: no mode bits to read.
#[cfg(not(unix))]
fn executable(file: &Path) -> bool {
    file.is_file()
}

#[cfg(test)]
mod tests {
    use lightbox_core::Answer;

    #[test]
    fn uninstall_is_refused_while_the_plist_stays_and_answers_none_installed_once_gone() {
        let name = format!("{}-removed-{}", env!("CARGO_PKG_NAME"), std::process::id());
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        // A directory where the plist goes: removing a file there fails.
        let plist = dir.join("agent.plist");
        std::fs::create_dir_all(&plist).unwrap();
        let stays = super::removed(&plist);
        std::fs::remove_dir(&plist).unwrap();
        let gone = super::removed(&plist);
        let _ = std::fs::remove_dir_all(&dir);
        let Answer::Refused { faults, .. } = stays else {
            panic!("a plist that stays is refused: {stays:?}");
        };
        let removing = format!("removing {}: ", plist.display());
        assert!(faults[0].message.starts_with(&removing), "{faults:?}");
        assert!(
            matches!(
                gone,
                Answer::Installed {
                    installed: false,
                    ..
                }
            ),
            "{gone:?}"
        );
    }
}
