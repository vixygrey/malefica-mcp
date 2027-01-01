//! The Malefica library.
//!
//! Malefica runs a project's committed test commands, records what it observed
//! in a hash-chained evidence record, and presents that evidence to reviewers.
//! See `docs/decisions/` for the design.

pub mod adapters;
pub mod adoption;
pub mod base_config;
pub mod base_ref;
pub mod cancel;
pub mod chain_merge;
pub mod check_edit;
pub mod ci_install;
pub mod ci_verify;
pub mod command_set;
pub mod commit_check;
pub mod commit_hooks;
pub mod committed_config;
pub mod config;
pub mod config_check;
pub mod cycle;
pub mod detect;
pub mod digest;
pub mod disclosure;
pub mod edit_check;
pub mod edit_payload;
pub mod evidence_commit;
pub mod file_class;
pub mod file_pattern;
pub mod final_code;
pub mod fs_boundary;
pub mod gate_diagnostics;
pub mod gate_environment;
pub mod gate_queue;
pub mod gate_run;
pub mod gate_runner;
pub mod gates_config;
pub mod hook_install;
pub mod hook_status;
pub mod init;
pub mod pr_check;
pub mod pr_statement;
pub mod progress;
pub mod push_check;
pub mod record_entry;
pub mod record_hash;
pub mod record_query;
pub mod record_store;
pub mod record_trailer;
pub mod record_verify;
pub mod record_view;
pub mod refusal_code;
pub mod regex_util;
pub mod repository_state;
pub mod rules_config;
pub mod settings_history;
pub mod settings_signature;
pub mod slice;
pub mod state_dir;
pub mod status;
pub mod task_record;
pub mod tdd;
pub mod tdd_step;
pub mod test_integrity;
pub mod test_selector;
pub mod tested_content;
pub mod trust;
pub mod trust_command;
pub mod verify_gate;

#[cfg(test)]
#[path = "format_vectors_tests.rs"]
mod format_vectors;
#[cfg(test)]
mod test_git;
#[cfg(test)]
mod test_project;
#[cfg(test)]
mod test_tamper;
#[cfg(test)]
mod test_terminal;
