//! The LaunchAgent that keeps `lightbox serve` running (ADR 0002), as data:
//! its label, its plist, the page `open` shows, and what `doctor` makes of
//! its state.

use serde::{Deserialize, Serialize};

use crate::{BINARY, Finding};

/// The LaunchAgent's label: `orca-studio.*`, so mac-studio-setup's boot
/// loader reloads it after a reboot.
pub const LABEL: &str = "orca-studio.lightbox";

/// The LaunchAgent's plist, under the home directory.
pub const PLIST: &str = "Library/LaunchAgents/orca-studio.lightbox.plist";

/// The file `serve` logs to, under the home directory.
pub const LOG: &str = "Library/Logs/lightbox/serve.log";

/// The plist of the agent that runs `program` (this binary, by its absolute
/// path) with `args`, logging to `log`, in `home`: loaded only into the
/// Background session (`user/<UID>`), and started again whenever it ends.
pub fn plist(program: &str, args: &[String], log: &str, home: &str) -> String {
    let mut arguments = format!("    <string>{}</string>\n", escaped(program));
    for arg in args {
        arguments.push_str(&format!("    <string>{}</string>\n", escaped(arg)));
    }
    let (label, log, home) = (escaped(LABEL), escaped(log), escaped(home));
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">
<!-- Written by `{BINARY} install`; `{BINARY} install --off` removes it. -->
<plist version=\"1.0\">
<dict>
  <key>Label</key><string>{label}</string>
  <key>LimitLoadToSessionType</key><string>Background</string>
  <key>WorkingDirectory</key><string>{home}</string>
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

/// Where `serve` answers on `port`.
pub fn url(port: u16) -> String {
    format!("http://127.0.0.1:{port}")
}

/// The page `open` shows on `port`: batch `batch`'s, else every project's.
pub fn page(port: u16, batch: Option<i64>) -> String {
    match batch {
        Some(batch) => format!("{}/batches/{batch}", url(port)),
        None => format!("{}/", url(port)),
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
}

impl AgentReport {
    /// What is wrong with an installed agent, each with its fix: none for
    /// one not installed, which the person chose.
    pub fn findings(&self) -> Vec<Finding> {
        let install = format!("{BINARY} install");
        if !self.installed {
            Vec::new()
        } else if !self.loaded {
            vec![Finding {
                finding: format!("the LaunchAgent {} is installed but not loaded", self.plist),
                fix: install,
            }]
        } else if !self.answers {
            let url = match &self.url {
                Some(url) => url.clone(),
                None => String::from("DEV_PORT_BASE plus 95, with DEV_PORT_BASE unset"),
            };
            vec![Finding {
                finding: format!("the LaunchAgent {LABEL} is loaded, and nothing answers at {url}"),
                fix: format!("read ~/{LOG}, then run `{install}`"),
            }]
        } else {
            Vec::new()
        }
    }
}
