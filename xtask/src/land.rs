//! `cargo xtask land-check <pull request>`: whether a pull request may land on
//! the default branch, and which commit to push.
//!
//! The `Land` workflow pushes that commit with a deploy key that bypasses every
//! rule on the branch, so this check stands in for each rule the bypass skips.
//! It reads the rules that apply to the branch from GitHub, verifies every rule
//! it knows, and refuses any rule or setting it does not know, so a new rule
//! can never be bypassed without being checked.
//!
//! Rules enforced by the push itself need no check: the push is a plain,
//! non-force update of an existing branch, so `deletion` and
//! `non_fast_forward` hold, and a stale head is rejected by Git.

use std::process::Command;

use serde_json::Value;

use crate::error::XtaskError;
use crate::finding::{Check, Finding};

/// How many commits GitHub's compare endpoint returns in one response.
const MAX_COMPARED_COMMITS: usize = 250;

/// Check-run conclusions that satisfy a required status check, as GitHub
/// counts them for branch protection.
const PASSING_CONCLUSIONS: &[&str] = &["success", "neutral", "skipped"];

/// The pull request as GitHub reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullRequest {
    pub state: String,
    pub draft: bool,
    pub base: String,
    pub head: String,
}

/// One commit the pull request adds to the default branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    pub sha: String,
    pub parents: usize,
    pub verified: bool,
    pub reason: String,
}

/// How the head commit relates to the default branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comparison {
    /// `ahead` when the head is a fast-forward of the default branch.
    pub status: String,
    pub total: usize,
    pub commits: Vec<Commit>,
}

/// One rule that applies to the default branch.
#[derive(Debug, Clone, PartialEq)]
pub struct Rule {
    pub kind: String,
    pub parameters: serde_json::Map<String, Value>,
}

/// One check run on the head commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckRun {
    pub id: u64,
    pub name: String,
    pub status: String,
    pub conclusion: Option<String>,
    pub app: Option<u64>,
}

/// The pull request's review threads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Threads {
    pub unresolved: usize,
    /// False when GitHub has more threads than one response returned.
    pub complete: bool,
}

/// Everything the check reads from GitHub.
#[derive(Debug, Clone, PartialEq)]
pub struct Facts {
    pub number: u64,
    pub default_branch: String,
    pub pull: PullRequest,
    pub comparison: Comparison,
    pub rules: Vec<Rule>,
    pub runs: Vec<CheckRun>,
    pub threads: Threads,
}

/// Reads the facts for pull request `number` and judges them. On success the
/// result is the commit to push.
pub fn check(number_text: &str) -> Result<Result<String, Vec<Finding>>, XtaskError> {
    let number = number_text
        .parse::<u64>()
        .ok()
        .filter(|number| *number > 0)
        .ok_or_else(|| XtaskError::Usage {
            got: format!("land-check {number_text}"),
            usage: "usage: cargo xtask land-check <pull request number>",
        })?;
    Ok(judge(&fetch(number)?))
}

/// Decides whether the pull request may land. Every refusal says what to do
/// next.
pub fn judge(facts: &Facts) -> Result<String, Vec<Finding>> {
    let mut findings = Vec::new();
    let mut refuse = |problem: String, fix: &str| {
        findings.push(Finding::new(
            Check::Land,
            format!("pull request #{}", facts.number),
            problem,
            fix,
        ));
    };
    let pull = &facts.pull;
    let branch = &facts.default_branch;
    if pull.state != "open" {
        refuse(
            format!("it is {}, not open", pull.state),
            "land only an open pull request",
        );
    }
    if pull.draft {
        refuse(
            "it is a draft".to_string(),
            "mark it ready for review, then run Land again",
        );
    }
    if &pull.base != branch {
        refuse(
            format!("it targets `{}`, not `{branch}`", pull.base),
            "change its base branch, then run Land again",
        );
    }
    let comparison = &facts.comparison;
    match comparison.status.as_str() {
        "ahead" => {}
        "identical" => refuse(
            format!("it adds no commit that `{branch}` does not already have"),
            "close the pull request",
        ),
        other => refuse(
            format!("its head commit is not a fast-forward of `{branch}` ({other})"),
            "rebase it on the default branch, wait for its checks, then run Land again",
        ),
    }
    if comparison.total > comparison.commits.len() {
        refuse(
            format!(
                "it adds {} commits, and GitHub returned only {} to check",
                comparison.total,
                comparison.commits.len()
            ),
            "split it into smaller pull requests",
        );
    }
    for rule in &facts.rules {
        judge_rule(rule, facts, &mut refuse);
    }
    if findings.is_empty() {
        Ok(pull.head.clone())
    } else {
        Err(findings)
    }
}

/// The verdict for one rule.
fn judge_rule(rule: &Rule, facts: &Facts, refuse: &mut impl FnMut(String, &str)) {
    let commits = &facts.comparison.commits;
    match rule.kind.as_str() {
        // The Land push is a plain update of an existing branch.
        "deletion" | "non_fast_forward" => {}
        "required_linear_history" => {
            for commit in commits.iter().filter(|commit| commit.parents != 1) {
                refuse(
                    format!("commit {} is a merge commit", short(&commit.sha)),
                    "rebase the branch so it has no merge commits, then run Land again",
                );
            }
        }
        "required_signatures" => {
            for commit in commits.iter().filter(|commit| !commit.verified) {
                refuse(
                    format!(
                        "commit {} has no verified signature ({})",
                        short(&commit.sha),
                        commit.reason
                    ),
                    "sign it with a key on its author's GitHub account, push the branch, then run Land again",
                );
            }
        }
        "pull_request" => judge_pull_request_rule(&rule.parameters, facts, refuse),
        "required_status_checks" => judge_status_checks(&rule.parameters, facts, refuse),
        other => refuse(
            format!(
                "a `{other}` rule applies to the default branch, and land-check cannot verify it"
            ),
            "land this pull request by hand, or teach xtask/src/land.rs to verify the rule",
        ),
    }
}

/// The `pull_request` rule. Settings that need approving reviews are refused,
/// because nothing here can verify them yet.
fn judge_pull_request_rule(
    parameters: &serde_json::Map<String, Value>,
    facts: &Facts,
    refuse: &mut impl FnMut(String, &str),
) {
    for (name, value) in parameters {
        let needs_reviews = match name.as_str() {
            "required_approving_review_count" => value.as_u64() != Some(0),
            "require_code_owner_review" | "require_last_push_approval" => {
                value.as_bool() != Some(false)
            }
            "required_reviewers" => {
                !(value.is_null() || value.as_array().is_some_and(Vec::is_empty))
            }
            "required_review_thread_resolution" => {
                if value.as_bool() != Some(false) {
                    judge_threads(facts, refuse);
                }
                false
            }
            // These change nothing when no approving review is required, which
            // the settings above guarantee, or apply only to GitHub's merge
            // button, which Land does not use.
            "dismiss_stale_reviews_on_push"
            | "dismissal_restriction"
            | "require_extra_approval_for_unattributed_changes"
            | "allowed_merge_methods" => false,
            _ => true,
        };
        if needs_reviews {
            refuse(
                format!(
                    "the `pull_request` rule's `{name}` setting is not one land-check can verify"
                ),
                "land this pull request by hand, or teach xtask/src/land.rs to verify the setting",
            );
        }
    }
}

fn judge_threads(facts: &Facts, refuse: &mut impl FnMut(String, &str)) {
    if !facts.threads.complete {
        refuse(
            "it has more review threads than land-check reads".to_string(),
            "land this pull request by hand, or teach xtask/src/land.rs to page through threads",
        );
    } else if facts.threads.unresolved > 0 {
        refuse(
            format!(
                "it has {} unresolved review thread(s)",
                facts.threads.unresolved
            ),
            "resolve every review thread, then run Land again",
        );
    }
}

/// The `required_status_checks` rule. Each required check must have passed on
/// the head commit, judged by its most recent run from the required app.
fn judge_status_checks(
    parameters: &serde_json::Map<String, Value>,
    facts: &Facts,
    refuse: &mut impl FnMut(String, &str),
) {
    let head = short(&facts.pull.head);
    for (name, value) in parameters {
        match name.as_str() {
            "required_status_checks" => {
                let Some(required) = value.as_array() else {
                    refuse(
                        "the required status checks are not a list".to_string(),
                        "land this pull request by hand, and report the rule's shape in an issue",
                    );
                    continue;
                };
                for entry in required {
                    let Some(context) = entry.get("context").and_then(Value::as_str) else {
                        refuse(
                            "a required status check has no name".to_string(),
                            "land this pull request by hand, and report the rule's shape in an issue",
                        );
                        continue;
                    };
                    let app = entry.get("integration_id").and_then(Value::as_u64);
                    judge_check_run(context, app, &head, &facts.runs, refuse);
                }
            }
            // A fast-forward head is up to date with the branch, which is all
            // the strict policy asks. The branch already exists.
            "strict_required_status_checks_policy" | "do_not_enforce_on_create" => {}
            other => refuse(
                format!(
                    "the `required_status_checks` rule's `{other}` setting is not one land-check can verify"
                ),
                "land this pull request by hand, or teach xtask/src/land.rs to verify the setting",
            ),
        }
    }
}

fn judge_check_run(
    context: &str,
    app: Option<u64>,
    head: &str,
    runs: &[CheckRun],
    refuse: &mut impl FnMut(String, &str),
) {
    let latest = runs
        .iter()
        .filter(|run| run.name == context && (app.is_none() || run.app == app))
        .max_by_key(|run| run.id);
    match latest {
        None => refuse(
            format!("required check `{context}` has not run on {head}"),
            "wait for CI on the head commit, then run Land again",
        ),
        Some(run) if run.status != "completed" => refuse(
            format!(
                "required check `{context}` is still {} on {head}",
                run.status
            ),
            "wait for it to finish, then run Land again",
        ),
        Some(run) => {
            let conclusion = run.conclusion.as_deref().unwrap_or("none");
            if !PASSING_CONCLUSIONS.contains(&conclusion) {
                refuse(
                    format!("required check `{context}` concluded `{conclusion}` on {head}"),
                    "fix the failure, push, wait for the checks, then run Land again",
                );
            }
        }
    }
}

fn short(sha: &str) -> String {
    sha.chars().take(7).collect()
}

// ---- Reading the facts from GitHub ----

/// Reads every fact through the GitHub CLI, which uses `GH_TOKEN` in CI and
/// the developer's login locally. `{owner}/{repo}` comes from `GH_REPO` or the
/// current repository.
fn fetch(number: u64) -> Result<Facts, XtaskError> {
    let repository = gh(&["api", "repos/{owner}/{repo}"])?;
    let text = |value: &Value, pointer: &str, what: &str| {
        value
            .pointer(pointer)
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| unreadable(what, &format!("no `{pointer}`")))
    };
    let owner = text(&repository, "/owner/login", "the repository")?;
    let name = text(&repository, "/name", "the repository")?;
    let default_branch = text(&repository, "/default_branch", "the repository")?;
    let pull = parse_pull(&gh(&[
        "api",
        &format!("repos/{{owner}}/{{repo}}/pulls/{number}"),
    ])?)?;
    let branch = gh(&[
        "api",
        &format!("repos/{{owner}}/{{repo}}/branches/{default_branch}"),
    ])?;
    let base = text(&branch, "/commit/sha", "the default branch")?;
    let comparison = parse_comparison(&gh(&[
        "api",
        &format!(
            "repos/{{owner}}/{{repo}}/compare/{base}...{}?per_page={MAX_COMPARED_COMMITS}",
            pull.head
        ),
    ])?)?;
    let rules = parse_rules(&gh(&[
        "api",
        "--paginate",
        "--slurp",
        &format!("repos/{{owner}}/{{repo}}/rules/branches/{default_branch}"),
    ])?)?;
    let runs = parse_runs(&gh(&[
        "api",
        "--paginate",
        "--slurp",
        &format!(
            "repos/{{owner}}/{{repo}}/commits/{}/check-runs?per_page=100&filter=all",
            pull.head
        ),
    ])?)?;
    let threads = parse_threads(&gh(&[
        "api",
        "graphql",
        "-f",
        "query=query($owner: String!, $name: String!, $number: Int!) { repository(owner: $owner, name: $name) { pullRequest(number: $number) { reviewThreads(first: 100) { pageInfo { hasNextPage } nodes { isResolved } } } } }",
        "-F",
        &format!("owner={owner}"),
        "-F",
        &format!("name={name}"),
        "-F",
        &format!("number={number}"),
    ])?)?;
    Ok(Facts {
        number,
        default_branch,
        pull,
        comparison,
        rules,
        runs,
        threads,
    })
}

/// Runs `gh` and reads its output as JSON.
fn gh(args: &[&str]) -> Result<Value, XtaskError> {
    let request = format!("gh {}", args.join(" "));
    let output = Command::new("gh")
        .args(args)
        .output()
        .map_err(|source| XtaskError::Spawn {
            command: request.clone(),
            source,
        })?;
    if !output.status.success() {
        return Err(XtaskError::GitHub {
            request,
            reason: String::from_utf8_lossy(&output.stderr).trim().to_string(),
        });
    }
    serde_json::from_slice(&output.stdout).map_err(|error| unreadable(&request, &error.to_string()))
}

fn unreadable(what: &str, reason: &str) -> XtaskError {
    XtaskError::UnreadableOutput {
        command: what.to_string(),
        output: reason.to_string(),
    }
}

fn field<'a>(value: &'a Value, key: &str, what: &str) -> Result<&'a Value, XtaskError> {
    value
        .get(key)
        .ok_or_else(|| unreadable(what, &format!("no `{key}`")))
}

fn string(value: &Value, key: &str, what: &str) -> Result<String, XtaskError> {
    field(value, key, what)?
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| unreadable(what, &format!("`{key}` is not a string")))
}

/// The pages of a `--paginate --slurp` response, each an array, joined.
fn flatten_pages<'a>(
    pages: &'a Value,
    key: Option<&str>,
    what: &str,
) -> Result<Vec<&'a Value>, XtaskError> {
    let pages = pages
        .as_array()
        .ok_or_else(|| unreadable(what, "the pages are not a list"))?;
    let mut items = Vec::new();
    for page in pages {
        let list = match key {
            Some(key) => field(page, key, what)?,
            None => page,
        };
        items.extend(
            list.as_array()
                .ok_or_else(|| unreadable(what, "a page is not a list"))?,
        );
    }
    Ok(items)
}

fn parse_pull(value: &Value) -> Result<PullRequest, XtaskError> {
    let what = "the pull request";
    Ok(PullRequest {
        state: string(value, "state", what)?,
        draft: field(value, "draft", what)?
            .as_bool()
            .ok_or_else(|| unreadable(what, "`draft` is not a boolean"))?,
        base: string(field(value, "base", what)?, "ref", what)?,
        head: string(field(value, "head", what)?, "sha", what)?,
    })
}

fn parse_comparison(value: &Value) -> Result<Comparison, XtaskError> {
    let what = "the comparison";
    let commits = field(value, "commits", what)?
        .as_array()
        .ok_or_else(|| unreadable(what, "`commits` is not a list"))?
        .iter()
        .map(|commit| {
            let verification = commit
                .pointer("/commit/verification")
                .ok_or_else(|| unreadable(what, "a commit has no `verification`"))?;
            Ok(Commit {
                sha: string(commit, "sha", what)?,
                parents: field(commit, "parents", what)?
                    .as_array()
                    .map(Vec::len)
                    .ok_or_else(|| unreadable(what, "`parents` is not a list"))?,
                verified: field(verification, "verified", what)?
                    .as_bool()
                    .ok_or_else(|| unreadable(what, "`verified` is not a boolean"))?,
                reason: string(verification, "reason", what)?,
            })
        })
        .collect::<Result<Vec<_>, XtaskError>>()?;
    let total = field(value, "total_commits", what)?
        .as_u64()
        .and_then(|total| usize::try_from(total).ok())
        .ok_or_else(|| unreadable(what, "`total_commits` is not a count"))?;
    Ok(Comparison {
        status: string(value, "status", what)?,
        total,
        commits,
    })
}

fn parse_rules(pages: &Value) -> Result<Vec<Rule>, XtaskError> {
    let what = "the branch rules";
    flatten_pages(pages, None, what)?
        .into_iter()
        .map(|rule| {
            Ok(Rule {
                kind: string(rule, "type", what)?,
                parameters: match rule.get("parameters") {
                    None | Some(Value::Null) => serde_json::Map::new(),
                    Some(Value::Object(map)) => map.clone(),
                    Some(_) => return Err(unreadable(what, "`parameters` is not an object")),
                },
            })
        })
        .collect()
}

fn parse_runs(pages: &Value) -> Result<Vec<CheckRun>, XtaskError> {
    let what = "the check runs";
    flatten_pages(pages, Some("check_runs"), what)?
        .into_iter()
        .map(|run| {
            Ok(CheckRun {
                id: field(run, "id", what)?
                    .as_u64()
                    .ok_or_else(|| unreadable(what, "`id` is not a number"))?,
                name: string(run, "name", what)?,
                status: string(run, "status", what)?,
                conclusion: run
                    .get("conclusion")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                app: run.pointer("/app/id").and_then(Value::as_u64),
            })
        })
        .collect()
}

fn parse_threads(value: &Value) -> Result<Threads, XtaskError> {
    let what = "the review threads";
    let threads = value
        .pointer("/data/repository/pullRequest/reviewThreads")
        .ok_or_else(|| unreadable(what, "no `reviewThreads`"))?;
    let more = threads
        .pointer("/pageInfo/hasNextPage")
        .and_then(Value::as_bool)
        .ok_or_else(|| unreadable(what, "no `pageInfo.hasNextPage`"))?;
    let nodes = field(threads, "nodes", what)?
        .as_array()
        .ok_or_else(|| unreadable(what, "`nodes` is not a list"))?;
    let mut unresolved = 0;
    for node in nodes {
        if !field(node, "isResolved", what)?
            .as_bool()
            .ok_or_else(|| unreadable(what, "`isResolved` is not a boolean"))?
        {
            unresolved += 1;
        }
    }
    Ok(Threads {
        unresolved,
        complete: !more,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const HEAD: &str = "1111111111111111111111111111111111111111";

    fn rule(kind: &str, parameters: Value) -> Rule {
        Rule {
            kind: kind.to_string(),
            parameters: parameters.as_object().cloned().unwrap_or_default(),
        }
    }

    fn run(id: u64, name: &str, conclusion: &str) -> CheckRun {
        CheckRun {
            id,
            name: name.to_string(),
            status: "completed".to_string(),
            conclusion: Some(conclusion.to_string()),
            app: Some(15368),
        }
    }

    /// The rules and state of this repository's `protect-main` when Land
    /// was written, with every requirement met.
    fn facts() -> Facts {
        Facts {
            number: 36,
            default_branch: "main".to_string(),
            pull: PullRequest {
                state: "open".to_string(),
                draft: false,
                base: "main".to_string(),
                head: HEAD.to_string(),
            },
            comparison: Comparison {
                status: "ahead".to_string(),
                total: 1,
                commits: vec![Commit {
                    sha: HEAD.to_string(),
                    parents: 1,
                    verified: true,
                    reason: "valid".to_string(),
                }],
            },
            rules: vec![
                rule("deletion", Value::Null),
                rule("non_fast_forward", Value::Null),
                rule("required_linear_history", Value::Null),
                rule(
                    "pull_request",
                    json!({
                        "allowed_merge_methods": ["rebase"],
                        "dismiss_stale_reviews_on_push": true,
                        "require_code_owner_review": false,
                        "require_extra_approval_for_unattributed_changes": true,
                        "require_last_push_approval": false,
                        "required_approving_review_count": 0,
                        "required_review_thread_resolution": true,
                        "required_reviewers": []
                    }),
                ),
                rule(
                    "required_status_checks",
                    json!({
                        "do_not_enforce_on_create": false,
                        "required_status_checks": [
                            {"context": "check (ubuntu-latest)", "integration_id": 15368},
                            {"context": "check (macos-latest)", "integration_id": 15368},
                            {"context": "deny", "integration_id": 15368}
                        ],
                        "strict_required_status_checks_policy": true
                    }),
                ),
                rule("required_signatures", Value::Null),
            ],
            runs: vec![
                run(1, "check (ubuntu-latest)", "success"),
                run(2, "check (macos-latest)", "success"),
                run(3, "deny", "success"),
            ],
            threads: Threads {
                unresolved: 0,
                complete: true,
            },
        }
    }

    fn problems(facts: &Facts) -> Vec<String> {
        match judge(facts) {
            Ok(_) => Vec::new(),
            Err(findings) => findings.into_iter().map(|f| f.problem).collect(),
        }
    }

    #[test]
    fn a_pull_request_that_meets_every_rule_lands_its_head_commit() {
        assert_eq!(judge(&facts()).unwrap(), HEAD);
    }

    #[test]
    fn every_refusal_names_the_pull_request_and_a_next_step() {
        let mut facts = facts();
        facts.pull.draft = true;
        let findings = judge(&facts).unwrap_err();
        assert_eq!(findings[0].location, "pull request #36");
        assert!(findings[0].fix.contains("run Land again"));
    }

    #[test]
    fn closed_draft_and_mistargeted_pull_requests_are_refused() {
        let mut facts = facts();
        facts.pull.state = "closed".to_string();
        facts.pull.draft = true;
        facts.pull.base = "release".to_string();
        let found = problems(&facts);
        assert_eq!(found.len(), 3, "{found:?}");
        assert!(found[0].contains("closed"));
        assert!(found[1].contains("draft"));
        assert!(found[2].contains("`release`"));
    }

    #[test]
    fn only_a_fast_forward_lands() {
        for (status, expected) in [
            ("behind", "not a fast-forward"),
            ("diverged", "not a fast-forward"),
            ("identical", "adds no commit"),
        ] {
            let mut facts = facts();
            facts.comparison.status = status.to_string();
            let found = problems(&facts);
            assert_eq!(found.len(), 1, "{status}: {found:?}");
            assert!(found[0].contains(expected), "{status}: {found:?}");
        }
    }

    #[test]
    fn commits_beyond_what_github_returned_are_refused() {
        let mut facts = facts();
        facts.comparison.total = 251;
        assert!(problems(&facts)[0].contains("251 commits"));
    }

    #[test]
    fn unsigned_and_merge_commits_are_refused() {
        let mut facts = facts();
        facts.comparison.commits.push(Commit {
            sha: "2222222222222222222222222222222222222222".to_string(),
            parents: 2,
            verified: false,
            reason: "unknown_key".to_string(),
        });
        facts.comparison.total = 2;
        let found = problems(&facts);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(
            found
                .iter()
                .any(|p| p == "commit 2222222 is a merge commit")
        );
        assert!(
            found
                .iter()
                .any(|p| p == "commit 2222222 has no verified signature (unknown_key)")
        );
    }

    #[test]
    fn required_checks_must_pass_on_the_head_commit() {
        let mut missing = facts();
        missing.runs.retain(|run| run.name != "deny");
        assert_eq!(
            problems(&missing),
            [format!(
                "required check `deny` has not run on {}",
                &HEAD[..7]
            )]
        );

        let mut failed = facts();
        failed.runs[0].conclusion = Some("failure".to_string());
        assert!(problems(&failed)[0].contains("concluded `failure`"));

        let mut running = facts();
        running.runs[1].status = "in_progress".to_string();
        running.runs[1].conclusion = None;
        assert!(problems(&running)[0].contains("is still in_progress"));
    }

    #[test]
    fn the_most_recent_run_of_a_check_decides() {
        let mut rerun_passed = facts();
        rerun_passed.runs[0].conclusion = Some("failure".to_string());
        rerun_passed
            .runs
            .push(run(10, "check (ubuntu-latest)", "success"));
        assert!(problems(&rerun_passed).is_empty());

        let mut rerun_failed = facts();
        rerun_failed.runs.push(run(10, "deny", "failure"));
        assert_eq!(problems(&rerun_failed).len(), 1);
    }

    #[test]
    fn a_check_from_another_app_does_not_count() {
        let mut facts = facts();
        facts.runs[2].app = Some(1);
        assert!(problems(&facts)[0].contains("`deny` has not run"));
    }

    #[test]
    fn neutral_and_skipped_conclusions_pass() {
        let mut facts = facts();
        facts.runs[0].conclusion = Some("neutral".to_string());
        facts.runs[1].conclusion = Some("skipped".to_string());
        assert!(problems(&facts).is_empty());
    }

    #[test]
    fn unresolved_or_unread_review_threads_are_refused() {
        let mut unresolved = facts();
        unresolved.threads.unresolved = 2;
        assert!(problems(&unresolved)[0].contains("2 unresolved"));

        let mut unread = facts();
        unread.threads.complete = false;
        assert!(problems(&unread)[0].contains("more review threads"));
    }

    #[test]
    fn review_settings_land_check_cannot_verify_are_refused() {
        for (name, value) in [
            ("required_approving_review_count", json!(1)),
            ("require_code_owner_review", json!(true)),
            ("require_last_push_approval", json!(true)),
            (
                "required_reviewers",
                json!([{"file_patterns": ["*"], "minimum_approvals": 1}]),
            ),
            ("a_setting_github_adds_later", json!(false)),
        ] {
            let mut facts = facts();
            facts.rules[3].parameters.insert(name.to_string(), value);
            let found = problems(&facts);
            assert_eq!(found.len(), 1, "{name}: {found:?}");
            assert!(found[0].contains(&format!("`{name}`")), "{found:?}");
        }
    }

    #[test]
    fn unknown_rules_and_status_check_settings_are_refused() {
        let mut unknown_rule = facts();
        unknown_rule.rules.push(rule("merge_queue", json!({})));
        assert!(problems(&unknown_rule)[0].contains("`merge_queue` rule"));

        let mut unknown_setting = facts();
        unknown_setting.rules[4]
            .parameters
            .insert("a_setting_github_adds_later".to_string(), json!(true));
        assert!(problems(&unknown_setting)[0].contains("`a_setting_github_adds_later`"));

        let mut malformed = facts();
        malformed.rules[4].parameters.insert(
            "required_status_checks".to_string(),
            json!([{"integration_id": 1}]),
        );
        assert!(problems(&malformed)[0].contains("has no name"));
    }

    #[test]
    fn github_responses_are_read() {
        let pull = parse_pull(&json!({
            "state": "open", "draft": false,
            "base": {"ref": "main"}, "head": {"sha": HEAD}
        }))
        .unwrap();
        assert_eq!(pull, facts().pull);

        let comparison = parse_comparison(&json!({
            "status": "ahead", "total_commits": 1,
            "commits": [{
                "sha": HEAD, "parents": [{"sha": "0"}],
                "commit": {"verification": {"verified": true, "reason": "valid"}}
            }]
        }))
        .unwrap();
        assert_eq!(comparison, facts().comparison);

        let rules = parse_rules(&json!([[
            {"type": "deletion"},
            {"type": "required_status_checks", "parameters": {"strict_required_status_checks_policy": true}}
        ]]))
        .unwrap();
        assert_eq!(rules.len(), 2);
        assert!(rules[0].parameters.is_empty());

        let runs = parse_runs(&json!([
            {"check_runs": [{"id": 1, "name": "deny", "status": "completed", "conclusion": "success", "app": {"id": 15368}}]},
            {"check_runs": [{"id": 2, "name": "deny", "status": "queued", "conclusion": null, "app": {"id": 15368}}]}
        ]))
        .unwrap();
        assert_eq!(runs.len(), 2);
        assert_eq!(runs[1].conclusion, None);

        let threads = parse_threads(
            &json!({"data": {"repository": {"pullRequest": {"reviewThreads": {
                "pageInfo": {"hasNextPage": false},
                "nodes": [{"isResolved": true}, {"isResolved": false}]
            }}}}}),
        )
        .unwrap();
        assert_eq!(
            threads,
            Threads {
                unresolved: 1,
                complete: true
            }
        );
    }

    #[test]
    fn unreadable_github_responses_are_errors() {
        assert!(parse_pull(&json!({"state": "open"})).is_err());
        assert!(parse_comparison(&json!({"status": "ahead", "commits": [{"sha": HEAD}]})).is_err());
        assert!(parse_rules(&json!([[{"parameters": {}}]])).is_err());
        assert!(parse_rules(&json!([[{"type": "x", "parameters": []}]])).is_err());
        assert!(parse_runs(&json!([{"runs": []}])).is_err());
        assert!(parse_threads(&json!({"data": {}})).is_err());
    }

    #[test]
    fn the_pull_request_number_must_be_a_positive_whole_number() {
        for text in ["0", "-1", "abc", "1.5", ""] {
            assert!(
                matches!(check(text), Err(XtaskError::Usage { .. })),
                "{text:?}"
            );
        }
    }
}
