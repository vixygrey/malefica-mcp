//! Tests for the result's statement.

use crate::pr_check::VERIFIER_ID;
use crate::pr_check::tests::Pr;
use crate::test_git::write;

#[test]
fn a_passing_check_states_what_it_judged_and_under_which_rules() {
    let pr = Pr::new();
    write(pr.root(), "src/lib.rs", "fn a() { 1; }\n");
    pr.observe(&["src/lib.rs"]);
    pr.commit("feat: change a");
    let judgement = pr.judge();
    let time = jiff::Timestamp::from_second(1_800_000_000).unwrap();
    let statement = judgement.statement(time).unwrap();
    assert_eq!(statement["_type"], "https://in-toto.io/Statement/v1");
    assert_eq!(
        statement["predicateType"],
        "https://in-toto.io/attestation/svr/v0.2"
    );
    let subject = serde_json::json!([
        { "name": "head", "digest": { "gitCommit": judgement.head.as_str() } },
        { "name": "head-tree", "digest": { "gitTree": judgement.head_tree.as_str() } },
    ]);
    assert_eq!(statement["subject"], subject);
    let verifier = &statement["predicate"]["verifier"];
    assert_eq!(verifier["id"], VERIFIER_ID);
    assert_eq!(VERIFIER_ID, "https://malefica-mcp.dev/verifier/check-pr/v1");
    let policies = serde_json::json!([
        { "name": "base", "digest": { "gitCommit": pr.base.as_str() } },
        { "name": ".malefica/config", "digest": { "gitTree": judgement.config_tree } },
        { "name": "commands", "digest": { "sha256": pr.commands().as_str() } },
    ]);
    assert_eq!(verifier["policies"], policies);
    assert_eq!(
        statement["predicate"]["timeCreated"],
        "2027-01-15T08:00:00Z"
    );
}
