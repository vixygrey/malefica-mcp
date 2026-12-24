//! The result's in-toto Statement (the pull-request-check decision).

use serde_json::{Value, json};

use crate::committed_config::CONFIG_DIR;
use crate::pr_check::{Judgement, VERIFIER_ID};

impl Judgement {
    /// The unsigned in-toto Statement of the pull-request-check decision, or `None`
    /// when the check failed.
    pub fn statement(&self, time_created: jiff::Timestamp) -> Option<Value> {
        self.passed().then(|| {
            json!({
                "_type": "https://in-toto.io/Statement/v1",
                "subject": [
                    { "name": "head", "digest": { "gitCommit": self.head.as_str() } },
                    { "name": "head-tree", "digest": { "gitTree": self.head_tree.as_str() } },
                ],
                "predicateType": "https://in-toto.io/attestation/svr/v0.2",
                "predicate": {
                    "verifier": {
                        "id": VERIFIER_ID,
                        "policies": [
                            { "name": "base", "digest": { "gitCommit": self.base.as_str() } },
                            { "name": CONFIG_DIR, "digest": { "gitTree": self.config_tree } },
                            { "name": "commands", "digest": { "sha256": self.commands.as_str() } },
                        ],
                    },
                    "timeCreated": time_created.strftime("%Y-%m-%dT%H:%M:%SZ").to_string(),
                    "properties": self.properties(),
                },
            })
        })
    }
}

#[cfg(test)]
#[path = "pr_statement_tests.rs"]
mod tests;
