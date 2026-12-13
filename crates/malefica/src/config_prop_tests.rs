//! Property tests for the secret denylist, which decides what never leaves the machine.

use std::path::Path;

use proptest::prelude::*;

use super::*;

fn segment() -> impl Strategy<Value = String> {
    "[a-z0-9_-]{1,10}"
}

fn directories() -> impl Strategy<Value = String> {
    proptest::collection::vec(segment(), 0..4).prop_map(|parts| {
        parts
            .into_iter()
            .map(|part| format!("{part}/"))
            .collect::<String>()
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn a_secret_marker_anywhere_in_any_case_is_secret(
        dirs in directories(),
        before in "[a-z0-9_]{0,6}",
        after in "[a-z0-9_.]{0,6}",
        marker in prop_oneof![Just("secret"), Just("credentials")],
        upper in proptest::collection::vec(any::<bool>(), 11),
    ) {
        let marker: String = marker
            .chars()
            .zip(upper)
            .map(|(c, up)| if up { c.to_ascii_uppercase() } else { c })
            .collect();
        let path = format!("{dirs}{before}{marker}{after}");
        prop_assert!(is_secret_path(Path::new(&path)), "{}", path);
    }

    #[test]
    fn every_env_file_and_pem_file_is_secret(dirs in directories(), suffix in proptest::option::of("[a-z]{1,8}"), name in segment()) {
        let env = match &suffix {
            Some(suffix) => format!("{dirs}.env.{suffix}"),
            None => format!("{dirs}.env"),
        };
        prop_assert!(is_secret_path(Path::new(&env)), "{}", env);
        let pem = format!("{dirs}{name}.pem");
        prop_assert!(is_secret_path(Path::new(&pem)), "{}", pem);
    }

    #[test]
    fn paths_without_a_marker_are_not_secret(dirs in directories(), name in "[a-df-z0-9_]{1,12}", ext in prop_oneof![Just("rs"), Just("md"), Just("toml"), Just("py")]) {
        // No `e` in the name, so it cannot spell `secret`, `credentials`, or `.env`.
        let path = format!("{dirs}{name}.{ext}");
        let marked = ["secret", "credentials"].iter().any(|m| path.contains(m));
        prop_assume!(!marked);
        prop_assert!(!is_secret_path(Path::new(&path)), "{}", path);
    }
}
