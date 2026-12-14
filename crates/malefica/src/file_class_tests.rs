//! Unit tests for file classes: the defaults, the precedence, replacement, and errors.

use std::fmt::Write as _;

use super::*;

fn class(path: &str) -> FileClass {
    FileClasses::defaults().classify(path).unwrap()
}

fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(ToString::to_string).collect()
}

#[test]
fn default_test_patterns_cover_each_language() {
    for path in [
        "tests/api.rs",
        "crates/core/tests/api.rs",
        "benches/speed.rs",
        "src/foo/tests.rs",
        "pkg/store/store_test.go",
        "pkg/store/testdata/input.json",
        "web/src/button.test.tsx",
        "web/src/button.spec.ts",
        "lib/util.test.mjs",
        "web/src/__tests__/button.js",
        "web/src/__mocks__/api.js",
        "web/e2e/login.ts",
        "test_users.py",
        "app/users_test.py",
        "app/conftest.py",
        "app/tests.py",
        "src/test/java/AppTest.java",
        "app/src/androidTest/MainTest.kt",
        "UserTest.kt",
        "UserTests.kt",
        "spec/user_spec.rb",
        "lib/user_test.rb",
        "App.Tests/UserTests.cs",
        "UserTest.cs",
        "Tests/AppTests/LoginTests.swift",
        "Sources/LoginTests.swift",
        "src/UserTest.php",
        "src/UserSpec.scala",
        "src/UserTest.scala",
        "src/parser_test.cc",
        "src/parser_test.cpp",
        "src/parser_unittest.cc",
        "test/helpers.sh",
    ] {
        assert_eq!(class(path), FileClass::Test, "{path}");
    }
}

#[test]
fn narrow_test_patterns_do_not_catch_ordinary_names() {
    // `specs/` belongs to spec frameworks, and name fragments are not test markers.
    for (path, expected) in [
        ("specs/001-feature/plan.md", FileClass::Other),
        ("specs/001-feature/tasks.ts", FileClass::Implementation),
        ("src/contest.py", FileClass::Implementation),
        ("src/latest.rs", FileClass::Implementation),
        ("src/testing_utils.go", FileClass::Implementation),
        ("fixtures/seed.js", FileClass::Implementation),
        ("mocks/server.ts", FileClass::Implementation),
        ("src/tests_helper.rs", FileClass::Implementation),
        // Sibling test files are a project convention, not a test runner's (#8).
        ("src/record_store_tests.rs", FileClass::Implementation),
        ("src/run_tests.rs", FileClass::Implementation),
        // A file named like a test directory is not inside one.
        ("src/tests", FileClass::Implementation),
    ] {
        assert_eq!(class(path), expected, "{path}");
    }
}

#[test]
fn default_build_patterns_cover_manifests_lockfiles_scripts_and_configuration() {
    for path in [
        "Cargo.toml",
        "crates/core/Cargo.toml",
        "Cargo.lock",
        "build.rs",
        "rust-toolchain.toml",
        ".cargo/config.toml",
        "package.json",
        "web/package-lock.json",
        "pnpm-lock.yaml",
        "yarn.lock",
        "bun.lockb",
        "tsconfig.json",
        "go.mod",
        "go.sum",
        "pyproject.toml",
        "requirements.txt",
        "requirements-dev.txt",
        "Pipfile",
        "setup.py",
        "setup.cfg",
        "Gemfile",
        "pom.xml",
        "app/build.gradle",
        "settings.gradle.kts",
        "build.sbt",
        "Package.swift",
        "App/App.csproj",
        "App.sln",
        "Directory.Build.props",
        "CMakeLists.txt",
        "cmake/deps.cmake",
        "meson.build",
        "Makefile",
        ".github/workflows/ci.yml",
        ".eslintrc",
        ".npmrc",
        "tox.ini",
        "tsconfig.base.jsonc",
        ".gitattributes",
    ] {
        assert_eq!(class(path), FileClass::Build, "{path}");
    }
}

#[test]
fn default_other_patterns_cover_documents_assets_licenses_and_metadata() {
    for path in [
        "README.md",
        "docs/decisions/0001-x.md",
        "docs/guide.rst",
        "docs/guide.adoc",
        "notes.txt",
        ".assets/masthead.png",
        "img/photo.jpeg",
        "fonts/body.woff2",
        "manual.pdf",
        "LICENSE",
        "LICENSE-MIT",
        "COPYING",
        "NOTICE",
        "AUTHORS",
        ".github/CODEOWNERS",
        ".gitignore",
        "web/.gitignore",
        ".editorconfig",
        ".mailmap",
        ".git-blame-ignore-revs",
    ] {
        assert_eq!(class(path), FileClass::Other, "{path}");
    }
}

#[test]
fn files_that_can_carry_logic_are_implementation_by_default() {
    // SVG and MDX can embed scripts and components, and other patterns never name a
    // directory, so code under docs/ or .github/ is still judged.
    for path in [
        "src/lib.rs",
        "app/views/index.vue",
        "lib/app.ex",
        "db/schema.sql",
        "templates/page.jinja",
        "icon.svg",
        "docs/intro.mdx",
        "docs/build_site.py",
        ".github/scripts/release.sh",
        ".node-version",
        ".dockerignore",
    ] {
        assert_eq!(class(path), FileClass::Implementation, "{path}");
    }
}

#[test]
fn test_wins_over_build_and_build_wins_over_other() {
    // `testdata/` is test even for a configuration format.
    assert_eq!(class("pkg/testdata/input.json"), FileClass::Test);
    assert_eq!(class("tests/Cargo.toml"), FileClass::Test);
    // `requirements.txt` is build even though `*.txt` is other.
    assert_eq!(class("requirements.txt"), FileClass::Build);
    let classes = FileClasses::new(
        Some(&strings(&["*.rs"])),
        Some(&strings(&["*.rs", "*.md"])),
        Some(&strings(&["*.md", "*.go"])),
    )
    .unwrap();
    assert_eq!(classes.classify("a.rs").unwrap(), FileClass::Test);
    assert_eq!(classes.classify("a.md").unwrap(), FileClass::Build);
    assert_eq!(classes.classify("a.go").unwrap(), FileClass::Other);
    assert_eq!(classes.classify("a.py").unwrap(), FileClass::Implementation);
}

#[test]
fn the_malefica_directory_is_always_other() {
    let everything = strings(&["**"]);
    let classes = FileClasses::new(Some(&everything), Some(&everything), Some(&[])).unwrap();
    for path in [
        ".malefica/evidence/abc.json",
        ".malefica/config/gates.toml",
        ".malefica/a/b/c.rs",
    ] {
        assert_eq!(classes.classify(path).unwrap(), FileClass::Other, "{path}");
        assert_eq!(class(path), FileClass::Other, "{path}");
    }
    // Only the directory itself, spelled as git records it, at the root.
    assert_eq!(classes.classify(".malefica").unwrap(), FileClass::Test);
    assert_eq!(classes.classify(".MALEFICA/x.rs").unwrap(), FileClass::Test);
    assert_eq!(
        classes.classify("sub/.malefica/x.rs").unwrap(),
        FileClass::Test
    );
}

#[test]
fn a_list_replaces_its_defaults_and_a_missing_list_keeps_them() {
    let classes = FileClasses::new(Some(&strings(&["checks/**"])), None, Some(&[])).unwrap();
    assert_eq!(classes.classify("checks/a.rs").unwrap(), FileClass::Test);
    assert_eq!(
        classes.classify("tests/a.rs").unwrap(),
        FileClass::Implementation
    );
    assert_eq!(classes.classify("Cargo.toml").unwrap(), FileClass::Build);
    // An empty `other` list replaces the defaults too, so documents are judged.
    assert_eq!(
        classes.classify("README.md").unwrap(),
        FileClass::Implementation
    );
    assert_eq!(classes.patterns(ClassKey::Test)[0].as_str(), "checks/**");
    assert!(classes.patterns(ClassKey::Other).is_empty());
    assert_eq!(classes.patterns(ClassKey::Build).len(), DEFAULT_BUILD.len());
}

#[test]
fn no_lists_give_the_defaults() {
    assert_eq!(
        FileClasses::new(None, None, None).unwrap(),
        FileClasses::defaults()
    );
}

#[test]
fn a_rejected_pattern_names_the_key_the_entry_and_the_reason() {
    let error = FileClasses::new(None, None, Some(&strings(&["*.md", "!docs/**"]))).unwrap_err();
    assert_eq!(
        error,
        ClassesError::Pattern {
            key: ClassKey::Other,
            index: 1,
            pattern: "!docs/**".to_string(),
            reason: PatternError::Reserved('!'),
        }
    );
    let message = error.to_string();
    assert!(
        message.starts_with(
            "`files.other` entry 2 in .malefica/config/gates.toml, `!docs/**`, contains `!`"
        ),
        "{message}"
    );
    assert!(
        message.contains("list each alternative as its own pattern"),
        "{message}"
    );
}

#[test]
fn every_key_is_named_in_its_errors() {
    let bad = strings(&["a//b"]);
    for (key, error) in [
        (ClassKey::Test, FileClasses::new(Some(&bad), None, None)),
        (ClassKey::Build, FileClasses::new(None, Some(&bad), None)),
        (ClassKey::Other, FileClasses::new(None, None, Some(&bad))),
    ] {
        let message = error.unwrap_err().to_string();
        assert!(
            message.starts_with(&format!("`{}`", key.key())),
            "{message}"
        );
    }
}

#[test]
fn a_list_is_bounded() {
    let longest: Vec<String> = (0..MAX_PATTERNS).map(|i| format!("f{i}")).collect();
    FileClasses::new(Some(&longest), None, None).unwrap();
    let too_many: Vec<String> = (0..=MAX_PATTERNS).map(|i| format!("f{i}")).collect();
    let error = FileClasses::new(None, Some(&too_many), None).unwrap_err();
    assert_eq!(
        error,
        ClassesError::TooMany {
            key: ClassKey::Build,
            count: MAX_PATTERNS + 1
        }
    );
    assert!(error.to_string().contains("combine patterns"), "{error}");
}

#[test]
fn a_reserved_character_in_a_file_name_is_matched_with_question_marks() {
    // The workaround `docs/gates-format.md` gives for names such as route files.
    let classes = FileClasses::new(None, None, Some(&strings(&["app/?id?/page.tsx"]))).unwrap();
    assert_eq!(
        classes.classify("app/[id]/page.tsx").unwrap(),
        FileClass::Other
    );
}

#[test]
fn a_path_that_is_not_normalized_is_refused() {
    let error = FileClasses::defaults()
        .classify("./src/lib.rs")
        .unwrap_err();
    assert_eq!(error.path, "./src/lib.rs");
}

#[test]
#[should_panic(expected = "invalid default file pattern `a//b`")]
fn a_rejected_default_is_a_programming_error() {
    parse_static(&["a//b"]);
}

/// The defaults as `init` writes them into `gates.toml`.
fn rendered_defaults() -> String {
    let mut out = String::from("[files]\n");
    for (key, list) in [
        ("test", DEFAULT_TEST),
        ("build", DEFAULT_BUILD),
        ("other", DEFAULT_OTHER),
    ] {
        writeln!(out, "{key} = [").unwrap();
        for pattern in list {
            writeln!(out, "    \"{pattern}\",").unwrap();
        }
        out.push_str("]\n");
    }
    out
}

#[test]
fn the_defaults_match_the_published_specification() {
    // A snapshot of the default lists: `docs/gates-format.md` publishes them, so any
    // change to a default shows up in review as a change to that document.
    let spec = include_str!("../../../docs/gates-format.md");
    let block = format!("```toml\n{}```\n", rendered_defaults());
    assert!(
        spec.contains(&block),
        "docs/gates-format.md must publish the default file classes exactly as Malefica uses them; replace its `[files]` block with:\n\n{block}"
    );
}

#[test]
fn no_default_appears_in_two_classes() {
    for pattern in DEFAULT_TEST {
        assert!(
            !DEFAULT_BUILD.contains(pattern) && !DEFAULT_OTHER.contains(pattern),
            "{pattern}"
        );
    }
    for pattern in DEFAULT_BUILD {
        assert!(!DEFAULT_OTHER.contains(pattern), "{pattern}");
    }
}
