//! Property tests for the `commands` digest: it changes exactly when a part that
//! decides what runs changes, and a set reads back from its own encoding.

use std::collections::BTreeSet;

use proptest::prelude::*;

use super::*;
use crate::gates_config::parse;

/// The parts of `gates.toml` that decide what runs, plus one that does not.
#[derive(Debug, Clone)]
struct Parts {
    verify: Vec<(String, String)>,
    template: String,
    allow: Vec<String>,
    timeout: u64,
}

impl Parts {
    fn text(&self) -> String {
        let mut text = format!("version = 1\n[verify]\ntimeout = \"{}s\"\n", self.timeout);
        for (name, run) in &self.verify {
            text.push_str(&format!(
                "[[verify.command]]\nname = \"{name}\"\nrun = \"{run}\"\n"
            ));
        }
        text.push_str(&format!("[test]\ntemplate = \"{}\"\n", self.template));
        let allow: Vec<String> = self
            .allow
            .iter()
            .map(|name| format!("\"{name}\""))
            .collect();
        text.push_str(&format!("[environment]\nallow = [{}]\n", allow.join(", ")));
        text
    }

    /// What trust covers: the commands in order, and the environment as a set.
    fn trusted(&self) -> (Vec<(String, String)>, String, BTreeSet<String>) {
        (
            self.verify.clone(),
            self.template.clone(),
            self.allow.iter().cloned().collect(),
        )
    }

    fn digest(&self) -> String {
        let gates = parse(self.text().as_bytes()).unwrap();
        CommandSet::of(&gates)
            .digest()
            .unwrap()
            .as_str()
            .to_string()
    }
}

fn parts() -> impl Strategy<Value = Parts> {
    (
        proptest::collection::btree_set("[a-c]{1,2}", 1..3),
        proptest::collection::vec("[a-c ]{1,4}", 3),
        proptest::sample::select(vec!["t {name}", "t {file}", "u {name}"]),
        proptest::collection::vec(proptest::sample::select(vec!["AA", "BB", "CC"]), 0..3),
        1u64..5,
    )
        .prop_map(|(names, runs, template, allow, timeout)| Parts {
            verify: names
                .into_iter()
                .zip(runs)
                .map(|(name, run)| (name, format!("x{run}")))
                .collect(),
            template: template.to_string(),
            allow: allow.into_iter().map(str::to_string).collect(),
            timeout,
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn the_digest_changes_exactly_when_what_runs_changes(a in parts(), b in parts()) {
        prop_assert_eq!(a.digest() == b.digest(), a.trusted() == b.trusted(), "{:?} vs {:?}", a, b);
    }

    #[test]
    fn a_set_reads_back_from_its_encoding(a in parts()) {
        let gates = parse(a.text().as_bytes()).unwrap();
        let set = CommandSet::of(&gates);
        let read: CommandSet = serde_json::from_str(&set.canonical().unwrap()).unwrap();
        prop_assert_eq!(read.digest().unwrap(), set.digest().unwrap());
        prop_assert_eq!(read, set);
    }
}
