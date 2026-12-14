//! Property tests for trust grants: they behave as a bounded, oldest-first set, and
//! the state reads back from its encoding exactly.

use proptest::prelude::*;

use std::sync::OnceLock;

use super::*;

/// The command sets the steps use, built once.
fn set(n: usize) -> CommandSet {
    static SETS: OnceLock<Vec<CommandSet>> = OnceLock::new();
    SETS.get_or_init(|| (0..40).map(super::tests::set).collect())[n].clone()
}

#[derive(Debug, Clone)]
enum Step {
    Grant(usize),
    Revoke(usize),
}

fn steps() -> impl Strategy<Value = Vec<Step>> {
    proptest::collection::vec(
        prop_oneof![
            3 => (0usize..40).prop_map(Step::Grant),
            1 => (0usize..40).prop_map(Step::Revoke),
        ],
        0..80,
    )
}

fn id() -> RepositoryId {
    RepositoryId {
        git_dir: "/r/.git".to_string(),
        root: ObjectId::parse(&"c".repeat(40)).unwrap(),
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn grants_behave_as_a_bounded_set_that_drops_the_oldest(steps in steps()) {
        let mut state = RepositoryState::empty(id());
        // The model: the trusted sets, oldest first.
        let mut model: Vec<usize> = Vec::new();
        for step in steps {
            match step {
                Step::Grant(n) => {
                    let granted = state.grant(set(n), TrustSource::Trust, jiff::Timestamp::UNIX_EPOCH).unwrap();
                    if model.contains(&n) {
                        prop_assert_eq!(granted, Granted::Already);
                    } else {
                        let dropped = (model.len() >= MAX_TRUSTED_SETS).then(|| model.remove(0));
                        model.push(n);
                        let expected = dropped.map(set);
                        let Granted::New { dropped } = granted else {
                            return Err(TestCaseError::fail("a new set was reported as already trusted"));
                        };
                        prop_assert_eq!(dropped.map(|grant| grant.commands), expected);
                    }
                }
                Step::Revoke(n) => {
                    let revoked = state.revoke(&set(n).digest().unwrap());
                    let position = model.iter().position(|m| *m == n);
                    prop_assert_eq!(revoked.is_some(), position.is_some());
                    if let Some(position) = position {
                        model.remove(position);
                    }
                }
            }
            let trusted: Vec<CommandSet> = state.trusted.iter().map(|g| g.commands.clone()).collect();
            let expected: Vec<CommandSet> = model.iter().copied().map(set).collect();
            prop_assert_eq!(trusted, expected);
        }
        prop_assert!(state.check().is_ok());
    }

    #[test]
    fn the_state_reads_back_from_its_encoding(
        grants in proptest::collection::btree_set(0usize..40, 0..10),
        base in proptest::option::of(proptest::option::of("[a-z]{1,8}")),
    ) {
        let mut state = RepositoryState::empty(id());
        for n in grants {
            state.grant(set(n), TrustSource::Init, jiff::Timestamp::UNIX_EPOCH).unwrap();
        }
        state.base = base.map(|base| match base {
            Some(remote) => BaseChoice::Ref {
                name: format!("refs/remotes/{remote}/main"),
                accepted: ObjectId::parse(&"d".repeat(40)).unwrap(),
            },
            None => BaseChoice::NoBase,
        });
        let read: RepositoryState = serde_json::from_str(&encode(&state).unwrap()).unwrap();
        prop_assert!(read.check().is_ok());
        prop_assert_eq!(read, state);
    }
}
