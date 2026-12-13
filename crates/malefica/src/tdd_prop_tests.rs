//! Property tests for the TDD step order: whatever an agent requests, the steps that
//! are accepted always form red, green, refactor, red, and so on.

use proptest::prelude::*;

use super::*;

fn step() -> impl Strategy<Value = TddStep> {
    prop_oneof![
        Just(TddStep::Red),
        Just(TddStep::Green),
        Just(TddStep::Refactor),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn accepted_steps_follow_the_cycle(requests in proptest::collection::vec(step(), 0..64)) {
        let cycle = [TddStep::Red, TddStep::Green, TddStep::Refactor];
        let mut current = None;
        let mut accepted = Vec::new();
        for requested in requests {
            match next_step(current, requested) {
                Ok(step) => {
                    prop_assert_eq!(step, requested);
                    accepted.push(step);
                    current = Some(step);
                }
                Err(error) => {
                    // A rejected request leaves the recorded step as it was, and names
                    // the one step that would have been accepted.
                    prop_assert_eq!(error.expected, allowed_after(current).as_str());
                }
            }
        }
        for (index, step) in accepted.iter().enumerate() {
            prop_assert_eq!(*step, cycle[index % 3]);
        }
    }

    #[test]
    fn exactly_one_step_is_allowed_after_any_state(current in proptest::option::of(step())) {
        let allowed: Vec<TddStep> = [TddStep::Red, TddStep::Green, TddStep::Refactor]
            .into_iter()
            .filter(|requested| next_step(current, *requested).is_ok())
            .collect();
        prop_assert_eq!(allowed, vec![allowed_after(current)]);
    }
}
