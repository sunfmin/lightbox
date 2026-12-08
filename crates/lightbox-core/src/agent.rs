//! The LaunchAgent that keeps `lightbox serve` running (ADR 0002), as data:
//! its label, its plist, the page `open` shows, and what `doctor` makes of
//! its state.

use serde::{Deserialize, Serialize};

use crate::{BINARY, Finding, NOTICED, VERSION};

/// The LaunchAgent's label: `orca-studio.*`, so mac-studio-setup's boot
/// loader reloads it after a reboot.
pub const LABEL: &str = "orca-studio.lightbox";

/// The LaunchAgent's plist, under the home directory.
pub const PLIST: &str = "Library/LaunchAgents/orca-studio.lightbox.plist";

/// The file `serve` logs to, under the home directory.
pub const LOG: &str = "Library/Logs/lightbox/serve.log";

/// The program `serve` runs to deliver a review, by name: the agent's
/// `PATH` must find it.
pub const TRACKER: &str = "factorium";

/// The plist of the agent that runs `program` (this binary, by its absolute
/// path) with `args`, logging to `log`, in `home`, its `PATH` `path` (the
/// one `install` ran under: launchd's own holds no Homebrew): loaded only
/// into the Background session (`user/<UID>`), and started again whenever
/// it ends.
pub fn plist(program: &str, args: &[String], log: &str, home: &str, path: &str) -> String {
    let mut arguments = format!("    <string>{}</string>\n", escaped(program));
    for arg in args {
        arguments.push_str(&format!("    <string>{}</string>\n", escaped(arg)));
    }
    let (label, log, home, path) = (escaped(LABEL), escaped(log), escaped(home), escaped(path));
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">
<!-- Written by `{BINARY} install`; `{BINARY} install --off` removes it. -->
<plist version=\"1.0\">
<dict>
  <key>Label</key><string>{label}</string>
  <key>LimitLoadToSessionType</key><string>Background</string>
  <key>WorkingDirectory</key><string>{home}</string>
  <key>EnvironmentVariables</key>
  <dict>
    <key>PATH</key><string>{path}</string>
  </dict>
  <key>ProgramArguments</key>
  <array>
{arguments}  </array>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><true/>
  <key>ThrottleInterval</key><integer>10</integer>
  <key>StandardOutPath</key><string>{log}</string>
  <key>StandardErrorPath</key><string>{log}</string>
</dict>
</plist>
"
    )
}

/// `text` as a plist's string: `&`, `<` and `>` escaped.
fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The port the agent's `serve` takes, from its `arguments`: the one after
/// `--port`; none where they give none.
pub fn port(arguments: &[&str]) -> Option<u16> {
    let at = arguments.iter().position(|arg| *arg == "--port")?;
    arguments.get(at.checked_add(1)?)?.parse().ok()
}

/// Where `serve` answers on `port`.
pub fn url(port: u16) -> String {
    format!("http://127.0.0.1:{port}")
}

/// The page `open` and `review` show of the pages at `base`
/// (`http://<address>`): the desk, at batch `batch` alone when one is named.
pub fn page(base: &str, batch: Option<i64>) -> String {
    match batch {
        Some(batch) => format!("{base}{}", crate::view::batch_page(batch)),
        None => format!("{base}/"),
    }
}

/// The line that brings `port` of this machine to another's browser.
pub fn tunnel(port: u16) -> String {
    format!("ssh -L {port}:127.0.0.1:{port} <this host>")
}

/// The LaunchAgent's state, as `doctor` reads it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct AgentReport {
    /// Its plist's path.
    pub plist: String,
    /// Whether its plist is there: the person's choice, `install` or not.
    pub installed: bool,
    /// Whether launchd has it loaded in `user/<UID>`.
    pub loaded: bool,
    /// Where `serve` answers; none without a port base.
    pub url: Option<String>,
    /// Whether `serve` answers its health check there.
    pub answers: bool,
    /// The release `serve` runs, as it answers `/api/version` there; none
    /// where nothing answers, or names none, as one older than this field.
    pub version: Option<String>,
    /// Where the agent's `PATH` finds `factorium`, which delivers each
    /// review; none where it does not, or the agent is not installed.
    pub factorium: Option<String>,
}

impl AgentReport {
    /// What is wrong with an installed agent, each with its fix: none for
    /// one not installed, which the person chose.
    pub fn findings(&self) -> Vec<Finding> {
        if !self.installed {
            return Vec::new();
        }
        let undelivered = self.factorium.is_none().then(|| Finding {
            finding: format!(
                "the LaunchAgent {}'s PATH finds no `{TRACKER}`: each review submitted through it is undelivered",
                self.plist
            ),
            fix: format!("run `{BINARY} install` from a shell whose PATH finds `{TRACKER}`"),
        });
        let outdated = self.outdated();
        self.serving()
            .into_iter()
            .chain(undelivered)
            .chain(outdated)
            .collect()
    }

    /// A `serve` answering of another release than this binary's, which
    /// answers by that release's rules, with its fix.
    fn outdated(&self) -> Option<Finding> {
        if !self.answers || self.version.as_deref() == Some(VERSION) {
            return None;
        }
        let url = self.url.as_deref().unwrap_or("its port");
        let runs = match &self.version {
            Some(version) => format!("{BINARY} {version}"),
            None => String::from("a release that names none"),
        };
        Some(Finding {
            finding: format!(
                "`serve` at {url} runs {runs}, and this binary is {BINARY} {VERSION}: it answers by that release's rules"
            ),
            fix: format!(
                "a `serve` whose binary was upgraded restarts on it within {NOTICED} seconds and its drain (`{BINARY} install --help`); else restart it, `launchctl kickstart -k user/$(id -u)/{LABEL}`"
            ),
        })
    }

    /// What is wrong with how an installed agent serves, with its fix.
    fn serving(&self) -> Option<Finding> {
        let install = format!("{BINARY} install");
        if self.loaded && self.answers {
            None
        } else if !self.loaded {
            Some(Finding {
                finding: format!("the LaunchAgent {} is installed but not loaded", self.plist),
                fix: install,
            })
        } else {
            let unset = "DEV_PORT_BASE plus 95, with DEV_PORT_BASE unset";
            let url = self.url.as_deref().unwrap_or(unset);
            Some(Finding {
                finding: format!("the LaunchAgent {LABEL} is loaded, and nothing answers at {url}"),
                fix: format!("read ~/{LOG}, then run `{install}`"),
            })
        }
    }
}
