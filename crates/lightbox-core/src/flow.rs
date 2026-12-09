//! The app's business flows, as its repo declares them in one file at its
//! root: each flow an ordered list of steps, each step a screen state the
//! manifests name (`shot`). `add` reads the file on the client and sends
//! it with the batch; the store keeps it as of that batch, and the desk
//! shows each flow's steps in order.

use serde::{Deserialize, Serialize};

use crate::language::is_tag;
use crate::{BINARY, Excuses, Fault, Refusal};

/// The flow file's name, at the root of the repo's worktree.
pub const FLOWS: &str = "lightbox.flows.json";

#[doc = include_str!("flows.md")]
#[derive(agent_help::Topic)]
#[topic(name = "flows")]
pub struct Method;

/// The flow file's `kind`.
pub const KIND: &str = "lightbox.flows";

/// The flow file: its kind and version, the language its labels, the names
/// and descriptions, are written in, and the app's flows in order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlowFile {
    pub kind: String,
    pub version: u32,
    #[serde(default)]
    pub language: Option<String>,
    pub flows: Vec<Flow>,
}

/// What an app's repo declares, as `add` and `next` read it there: its
/// flows, which may be no flow, none without a flow file; the language of
/// their labels; and what it excuses (ADR 0031).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Declared {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flows: Option<Vec<Flow>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default)]
    pub excuses: Excuses,
}

/// One flow: what a user does, in the app's own words, and the screen
/// states they walk through, in order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Flow {
    pub name: String,
    pub description: String,
    pub steps: Vec<Step>,
}

/// One step of a flow: a screen state, as a manifest names it, with its
/// name and description in the app's own words.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub name: String,
    pub description: String,
    pub screen: String,
    pub state: String,
}

impl FlowFile {
    /// What is wrong with it, the flow file at `file`: a kind or version
    /// lightbox does not read; a language that is no tag; a flow named twice, with no step, or with a
    /// name or description empty or of more than one line; a step with its
    /// name, description, screen or state so.
    pub fn faults(&self, file: &str) -> Vec<Fault> {
        let mut faults = Vec::new();
        if self.kind != KIND || self.version != 1 {
            let message = format!(
                "{file} is of the kind `{}`, version {}: lightbox reads `{KIND}`, version 1",
                self.kind, self.version
            );
            faults.push(Fault::bad_flows(message));
        }
        if let Some(language) = self.language.as_deref().filter(|tag| !is_tag(tag)) {
            let message = format!(
                "{file} is in the language `{language}`, no language tag, such as `en` or `zh-Hans`"
            );
            faults.push(Fault::bad_flows(message));
        }
        let mut names: Vec<&str> = Vec::new();
        for flow in &self.flows {
            let what = format!("{file}'s flow `{}`", flow.name);
            if names.contains(&flow.name.as_str()) {
                faults.push(Fault::bad_flows(format!("{what} is named twice")));
            }
            names.push(&flow.name);
            if flow.steps.is_empty() {
                faults.push(Fault::bad_flows(format!("{what} has no step")));
            }
            let lines = [flow.name.as_str(), flow.description.as_str()];
            if !lines.iter().all(|line| one_line(line)) {
                let message = format!(
                    "{what} has an empty name or description, or one of more than one line"
                );
                faults.push(Fault::bad_flows(message));
            }
            for step in &flow.steps {
                let fields = [
                    step.name.as_str(),
                    step.description.as_str(),
                    step.screen.as_str(),
                    step.state.as_str(),
                ];
                if !fields.iter().all(|field| one_line(field)) {
                    let message = format!(
                        "{what}'s step `{}` has an empty name, description, screen or state, or one of more than one line",
                        step.name
                    );
                    faults.push(Fault::bad_flows(message));
                }
            }
        }
        faults
    }
}

/// Whether `text` is one line, not blank.
fn one_line(text: &str) -> bool {
    !text.trim().is_empty() && !text.contains('\n')
}

impl Fault {
    /// A flow file `add` cannot read: `message` says which and why.
    pub fn bad_flows(message: String) -> Fault {
        let fix = format!("write {FLOWS} as `{BINARY} add --help` describes it");
        Fault::new(Refusal::BadFlows, message, fix)
    }
}
