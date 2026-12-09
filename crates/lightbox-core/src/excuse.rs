//! What an app's repo says is no gap (ADR 0032), each with its reason, in a
//! file of its own beside the flow file, which a tool may write.

use agent_help::Topic;
use serde::{Deserialize, Serialize};

use crate::flow::Method;
use crate::{Fault, Refusal};

/// The excuse file's name, at the root of the repo's worktree.
pub const EXCUSES: &str = "lightbox.excuses.json";

/// The excuse file's `kind`.
pub const KIND: &str = "lightbox.excuses";

/// The excuse file: its kind and version, and the excuses.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExcuseFile {
    pub kind: String,
    pub version: u32,
    /// The screens that belong in no flow.
    #[serde(default)]
    pub no_flow: Vec<Excuse>,
    /// The names that only look like a variant's.
    #[serde(default)]
    pub no_variant: Vec<Excuse>,
}

/// The excuses, as `add` and `next` send them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Excuses {
    #[serde(default)]
    pub no_flow: Vec<Excuse>,
    #[serde(default)]
    pub no_variant: Vec<Excuse>,
}

/// One excuse: of a screen, or of one state of it, and why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Excuse {
    pub screen: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    /// Why; one left out or blank is itself a gap.
    #[serde(default)]
    pub reason: String,
}

impl ExcuseFile {
    /// What is wrong with it, the excuse file at `file`: a kind or version
    /// lightbox does not read, or a state given to an excuse from the flows,
    /// which is a whole screen's.
    pub fn faults(&self, file: &str) -> Vec<Fault> {
        let mut faults = Vec::new();
        if self.kind != KIND || self.version != 1 {
            faults.push(Fault::bad_excuses(format!(
                "{file} is of the kind `{}`, version {}: lightbox reads `{KIND}`, version 1",
                self.kind, self.version
            )));
        }
        for excuse in self.no_flow.iter().filter(|one| one.state.is_some()) {
            faults.push(Fault::bad_excuses(format!(
                "{file} names a state of `{}` under `no_flow`: a whole screen is in a flow or in none",
                excuse.screen
            )));
        }
        faults
    }

    /// What it excuses.
    pub fn excuses(self) -> Excuses {
        Excuses {
            no_flow: self.no_flow,
            no_variant: self.no_variant,
        }
    }
}

/// Whether one of `excuses` is of `screen`, or of its `state`.
pub(crate) fn excused(excuses: &[Excuse], screen: &str, state: Option<&str>) -> bool {
    (excuses.iter()).any(|one| one.screen == screen && one.state.as_deref() == state)
}

impl Fault {
    /// An excuse file lightbox cannot read: `message` says which and why.
    pub fn bad_excuses(message: String) -> Fault {
        let fix = format!("write {EXCUSES} as `{}` describes it", Method::REFERENCE);
        Fault::new(Refusal::BadExcuses, message, fix)
    }
}
