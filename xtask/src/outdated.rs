//! Reports pinned tools that have fallen behind crates.io, and pinned language
//! toolchains that have fallen behind their release channel.
//!
//! Dependabot cannot update `xtask/tools.toml`, so a weekly CI job runs this
//! instead. Like Cargo's dependency cooldown, it ignores a release until it
//! has been published for the cooldown period, so the job does not fail the
//! day a new version appears.

use std::path::Path;
use std::process::Command;

use jiff::{SignedDuration, Timestamp};

use crate::error::{XtaskError, pattern, read};
use crate::finding::{Check, Finding};
use crate::tools::{self, Tool};

const USER_AGENT: &str = "malefica-xtask (https://github.com/vixygrey/malefica-mcp)";
const HOURS_PER_DAY: i64 = 24;

/// Compares every pin with the newest release that has cleared the cooldown.
pub fn check(root: &Path) -> Result<Vec<Finding>, XtaskError> {
    let cooldown = cooldown(root)?;
    let now = Timestamp::now();
    let mut findings = Vec::new();
    for tool in tools::pins(root)? {
        let record = fetch(&tool.name)?;
        findings.extend(compare(&tool, &record, now, cooldown)?);
    }
    for toolchain in tools::toolchains(root)? {
        // `[toolchains]` accepts only names xtask can check, which is only Go.
        if toolchain.name == "go" {
            findings.extend(compare_go(&toolchain.version, now, cooldown, &curl)?);
        }
    }
    Ok(findings)
}

/// The cooldown from `.cargo/config.toml`, so Cargo and this check agree.
pub fn cooldown(root: &Path) -> Result<SignedDuration, XtaskError> {
    let path = root.join(".cargo").join("config.toml");
    let fail = |reason: String| XtaskError::Cooldown {
        path: path.clone(),
        reason,
    };
    let table: toml::Table = read(&path)?
        .parse()
        .map_err(|error: toml::de::Error| fail(error.to_string()))?;
    let value = table
        .get("registry")
        .and_then(toml::Value::as_table)
        .and_then(|registry| registry.get("global-min-publish-age"))
        .and_then(toml::Value::as_str)
        .ok_or_else(|| fail("`registry.global-min-publish-age` is not set".to_string()))?;
    let days = pattern(r"^(\d+) days?$")?
        .captures(value)
        .and_then(|caps| caps[1].parse::<i64>().ok())
        .ok_or_else(|| fail(format!("`{value}` is not a whole number of days")))?;
    Ok(SignedDuration::from_hours(days * HOURS_PER_DAY))
}

/// The crates.io record of every version of `name`. The name has already been
/// checked as a crate name by `tools::parse_pins`.
fn fetch(name: &str) -> Result<String, XtaskError> {
    let url = format!("https://crates.io/api/v1/crates/{name}/versions");
    let registry = |reason: String| XtaskError::Registry {
        tool: name.to_string(),
        reason,
    };
    curl(&url).map_err(registry)
}

/// One published version.
struct Release {
    version: (u64, u64, u64),
    text: String,
    yanked: bool,
    published: Timestamp,
}

/// Reads the versions in a crates.io record. Only plain `x.y.z` releases are
/// candidates, so pre-releases and versions with build metadata are skipped.
fn releases(tool: &str, record: &str) -> Result<Vec<Release>, XtaskError> {
    let registry = |reason: String| XtaskError::Registry {
        tool: tool.to_string(),
        reason,
    };
    let plain = pattern(r"^(\d+)\.(\d+)\.(\d+)$")?;
    let json: serde_json::Value =
        serde_json::from_str(record).map_err(|error| registry(error.to_string()))?;
    let versions = json
        .get("versions")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| registry("the record has no `versions` list".to_string()))?;
    let mut releases = Vec::new();
    for entry in versions {
        let field = |key: &str| entry.get(key).and_then(serde_json::Value::as_str);
        let text = field("num").ok_or_else(|| registry("a version has no `num`".to_string()))?;
        let Some(caps) = plain.captures(text) else {
            continue;
        };
        let part = |index: usize| {
            caps[index]
                .parse::<u64>()
                .map_err(|e| registry(e.to_string()))
        };
        let published = field("created_at")
            .ok_or_else(|| registry(format!("{text} has no `created_at`")))?
            .parse::<Timestamp>()
            .map_err(|error| registry(format!("{text}: {error}")))?;
        releases.push(Release {
            version: (part(1)?, part(2)?, part(3)?),
            text: text.to_string(),
            yanked: entry
                .get("yanked")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false),
            published,
        });
    }
    Ok(releases)
}

/// Findings for one tool: its pin was yanked, or a newer release has cleared
/// the cooldown.
fn compare(
    tool: &Tool,
    record: &str,
    now: Timestamp,
    cooldown: SignedDuration,
) -> Result<Vec<Finding>, XtaskError> {
    let releases = releases(&tool.name, record)?;
    Ok(judge(
        &Pin {
            name: &tool.name,
            version: &tool.version,
            key: &tool.name,
            source: "crates.io",
            then: "run `cargo xtask install-tools`, and run the checks",
        },
        &releases,
        now,
        cooldown,
    ))
}

/// A pin as `judge` reports on it.
struct Pin<'a> {
    name: &'a str,
    version: &'a str,
    /// The key in `xtask/tools.toml`.
    key: &'a str,
    /// Where releases are published, for messages.
    source: &'a str,
    /// What to do after changing the pin.
    then: &'a str,
}

/// Findings for one pin against its releases: it is missing or yanked, or a newer
/// release has cleared the cooldown.
fn judge(
    pin: &Pin<'_>,
    releases: &[Release],
    now: Timestamp,
    cooldown: SignedDuration,
) -> Vec<Finding> {
    let location = "xtask/tools.toml".to_string();
    let mut findings = Vec::new();
    let pinned = releases.iter().find(|release| release.text == pin.version);
    match pinned {
        None => findings.push(Finding::new(
            Check::Tools,
            &location,
            format!("{} {} is not on {}", pin.name, pin.version, pin.source),
            format!("pin a version that exists, then {}", pin.then),
        )),
        Some(release) if release.yanked => findings.push(Finding::new(
            Check::Tools,
            &location,
            format!(
                "{} {} was yanked from {}",
                pin.name, pin.version, pin.source
            ),
            format!("pin a newer version, then {}", pin.then),
        )),
        Some(_) => {}
    }
    let newest = releases
        .iter()
        .filter(|release| !release.yanked && now.duration_since(release.published) >= cooldown)
        .max_by_key(|release| release.version);
    let pinned_version = pinned.map(|release| release.version);
    if let Some(newest) = newest
        && pinned_version.is_none_or(|pinned| newest.version > pinned)
    {
        findings.push(Finding::new(
            Check::Tools,
            &location,
            format!(
                "{} is pinned to {}, but {} has been out for at least {} days",
                pin.name,
                pin.version,
                newest.text,
                cooldown.as_hours() / HOURS_PER_DAY
            ),
            format!(
                "set `{}` to \"{}\" in xtask/tools.toml, {}",
                pin.key, newest.text, pin.then
            ),
        ));
    }
    findings
}

/// The Go module proxy publishes every Go release as a version of the
/// `golang.org/toolchain` module, with the time it was published.
const GO_PROXY: &str = "https://proxy.golang.org/golang.org/toolchain/@v";

/// The platform whose toolchain builds stand for each Go release; the list
/// pattern in `compare_go` names it too.
const GO_PLATFORM: &str = "linux-amd64";

/// Findings for the Go pin, against the releases on the Go module proxy.
fn compare_go(
    pinned: &str,
    now: Timestamp,
    cooldown: SignedDuration,
    get: &impl Fn(&str) -> Result<String, String>,
) -> Result<Vec<Finding>, XtaskError> {
    let proxy = |reason: String| XtaskError::Registry {
        tool: "go".to_string(),
        reason,
    };
    let list = get(&format!("{GO_PROXY}/list")).map_err(proxy)?;
    let plain = pattern(r"^v0\.0\.1-go(\d+)\.(\d+)\.(\d+)\.linux-amd64$")?;
    let mut candidates: Vec<((u64, u64, u64), String)> = Vec::new();
    for line in list.lines() {
        let Some(caps) = plain.captures(line.trim()) else {
            continue;
        };
        let part = |index: usize| caps[index].parse::<u64>().map_err(|e| proxy(e.to_string()));
        let version = (part(1)?, part(2)?, part(3)?);
        candidates.push((
            version,
            format!("{}.{}.{}", version.0, version.1, version.2),
        ));
    }
    let pinned_version = candidates
        .iter()
        .find(|(_, text)| text == pinned)
        .map(|(version, _)| *version);
    // Only the pin and the releases after it can change the result, so only their
    // publish times are fetched.
    let mut releases = Vec::new();
    for (version, text) in candidates {
        if pinned_version.is_some_and(|pin| version < pin) {
            continue;
        }
        let info = get(&format!("{GO_PROXY}/v0.0.1-go{text}.{GO_PLATFORM}.info")).map_err(proxy)?;
        let json: serde_json::Value =
            serde_json::from_str(&info).map_err(|error| proxy(format!("{text}: {error}")))?;
        let published = json
            .get("Time")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| proxy(format!("{text} has no `Time`")))?
            .parse::<Timestamp>()
            .map_err(|error| proxy(format!("{text}: {error}")))?;
        releases.push(Release {
            version,
            text,
            yanked: false,
            published,
        });
    }
    Ok(judge(
        &Pin {
            name: "go",
            version: pinned,
            key: "go",
            source: "the Go module proxy",
            then: "push, so CI installs it, and run the checks",
        },
        &releases,
        now,
        cooldown,
    ))
}

/// Fetches `url` with curl.
fn curl(url: &str) -> Result<String, String> {
    let output = Command::new("curl")
        .args(["--fail", "--silent", "--show-error", "--location"])
        .args(["--user-agent", USER_AGENT, url])
        .output()
        .map_err(|error| format!("cannot run curl: {error}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    String::from_utf8(output.stdout).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const WEEK: SignedDuration = SignedDuration::from_hours(7 * HOURS_PER_DAY);

    fn now() -> Timestamp {
        "2026-12-12T12:00:00Z".parse().unwrap()
    }

    fn tool(version: &str) -> Tool {
        Tool {
            name: "demo".into(),
            version: version.into(),
        }
    }

    fn record(versions: &[(&str, &str, bool)]) -> String {
        let entries: Vec<String> = versions
            .iter()
            .map(|(num, created, yanked)| {
                format!(r#"{{"num":"{num}","created_at":"{created}","yanked":{yanked}}}"#)
            })
            .collect();
        format!(r#"{{"versions":[{}]}}"#, entries.join(","))
    }

    #[test]
    fn a_pin_at_the_newest_eligible_release_passes() {
        let record = record(&[
            ("1.2.0", "2026-11-01T00:00:00Z", false),
            ("1.3.0", "2026-12-10T00:00:00Z", false),
        ]);
        assert!(
            compare(&tool("1.2.0"), &record, now(), WEEK)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn a_release_that_cleared_the_cooldown_is_reported() {
        let record = record(&[
            ("1.2.0", "2026-11-01T00:00:00Z", false),
            ("1.3.0", "2026-12-01T00:00:00Z", false),
        ]);
        let findings = compare(&tool("1.2.0"), &record, now(), WEEK).unwrap();
        assert_eq!(findings.len(), 1);
        assert!(findings[0].problem.contains("1.3.0"), "{:?}", findings[0]);
        assert!(findings[0].fix.contains("\"1.3.0\""));
    }

    #[test]
    fn the_cooldown_boundary_is_inclusive() {
        let exactly = record(&[
            ("1.2.0", "2026-11-01T00:00:00Z", false),
            ("1.3.0", "2026-12-05T12:00:00Z", false),
        ]);
        assert_eq!(
            compare(&tool("1.2.0"), &exactly, now(), WEEK)
                .unwrap()
                .len(),
            1
        );
        let just_under = record(&[
            ("1.2.0", "2026-11-01T00:00:00Z", false),
            ("1.3.0", "2026-12-05T12:00:01Z", false),
        ]);
        assert!(
            compare(&tool("1.2.0"), &just_under, now(), WEEK)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn versions_compare_by_number_not_by_text() {
        let record = record(&[
            ("0.9.0", "2026-10-01T00:00:00Z", false),
            ("0.10.0", "2026-11-01T00:00:00Z", false),
        ]);
        let findings = compare(&tool("0.9.0"), &record, now(), WEEK).unwrap();
        assert!(findings[0].problem.contains("0.10.0"));
    }

    #[test]
    fn yanked_pre_release_and_metadata_versions_are_not_candidates() {
        let record = record(&[
            ("1.2.0", "2026-11-01T00:00:00Z", false),
            ("1.3.0", "2026-11-02T00:00:00Z", true),
            ("2.0.0-rc.1", "2026-11-03T00:00:00Z", false),
            ("2.0.0+meta", "2026-11-04T00:00:00Z", false),
        ]);
        assert!(
            compare(&tool("1.2.0"), &record, now(), WEEK)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn a_yanked_or_unknown_pin_is_reported() {
        let record = record(&[
            ("1.2.0", "2026-11-01T00:00:00Z", true),
            ("1.3.0", "2026-12-10T00:00:00Z", false),
        ]);
        let yanked = compare(&tool("1.2.0"), &record, now(), WEEK).unwrap();
        assert!(yanked[0].problem.contains("yanked"));
        let unknown = compare(&tool("9.9.9"), &record, now(), WEEK).unwrap();
        assert!(unknown[0].problem.contains("not on crates.io"));
    }

    #[test]
    fn unreadable_records_are_errors() {
        for text in [
            "not json",
            "{}",
            r#"{"versions":[{"created_at":"2026-11-01T00:00:00Z"}]}"#,
            r#"{"versions":[{"num":"1.0.0"}]}"#,
            r#"{"versions":[{"num":"1.0.0","created_at":"yesterday"}]}"#,
        ] {
            let error = compare(&tool("1.0.0"), text, now(), WEEK).unwrap_err();
            assert!(matches!(error, XtaskError::Registry { .. }), "{text}");
        }
    }

    #[test]
    fn the_cooldown_is_read_from_the_cargo_config() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join(".cargo")).unwrap();
        let write =
            |text: &str| std::fs::write(dir.path().join(".cargo/config.toml"), text).unwrap();
        write("[registry]\nglobal-min-publish-age = \"7 days\"\n");
        assert_eq!(cooldown(dir.path()).unwrap(), WEEK);
        write("[registry]\nglobal-min-publish-age = \"1 day\"\n");
        assert_eq!(
            cooldown(dir.path()).unwrap(),
            SignedDuration::from_hours(24)
        );
        for text in [
            "",
            "[registry]\n",
            "[registry]\nglobal-min-publish-age = \"2 weeks\"\n",
            "[registry\n",
        ] {
            write(text);
            let error = cooldown(dir.path()).unwrap_err();
            assert!(matches!(error, XtaskError::Cooldown { .. }), "{text:?}");
        }
    }

    #[test]
    fn the_repository_cooldown_is_seven_days() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        assert_eq!(cooldown(root).unwrap(), WEEK);
    }

    /// A Go module proxy with `versions` published at the given times.
    fn proxy(
        versions: &'static [(&'static str, &'static str)],
    ) -> impl Fn(&str) -> Result<String, String> {
        move |url: &str| {
            if url.ends_with("/list") {
                let mut list: Vec<String> = versions
                    .iter()
                    .flat_map(|(v, _)| {
                        [
                            format!("v0.0.1-go{v}.linux-amd64"),
                            format!("v0.0.1-go{v}.darwin-arm64"),
                        ]
                    })
                    .collect();
                list.push("v0.0.1-go1.28rc1.linux-amd64".to_string());
                return Ok(list.join("\n"));
            }
            versions
                .iter()
                .find(|(v, _)| url.ends_with(&format!("go{v}.linux-amd64.info")))
                .map(|(v, time)| {
                    format!("{{\"Version\":\"v0.0.1-go{v}.linux-amd64\",\"Time\":\"{time}\"}}")
                })
                .ok_or_else(|| format!("404 for {url}"))
        }
    }

    #[test]
    fn a_go_pin_at_the_newest_cleared_release_passes() {
        let get = proxy(&[
            ("1.27.4", "2026-11-02T00:00:00Z"),
            ("1.27.5", "2026-12-01T00:00:00Z"),
            ("1.28.0", "2026-12-10T00:00:00Z"),
        ]);
        assert!(compare_go("1.27.5", now(), WEEK, &get).unwrap().is_empty());
    }

    #[test]
    fn a_go_release_that_cleared_the_cooldown_is_reported() {
        let get = proxy(&[
            ("1.27.4", "2026-11-02T00:00:00Z"),
            ("1.27.5", "2026-12-01T00:00:00Z"),
        ]);
        let findings = compare_go("1.27.4", now(), WEEK, &get).unwrap();
        assert_eq!(findings.len(), 1);
        let text = findings[0].to_string();
        assert!(
            text.contains("go is pinned to 1.27.4, but 1.27.5 has been out"),
            "{text}"
        );
        assert!(text.contains("set `go` to \"1.27.5\""), "{text}");
    }

    #[test]
    fn a_go_pin_the_proxy_does_not_have_is_reported() {
        let get = proxy(&[("1.27.5", "2026-12-01T00:00:00Z")]);
        let findings = compare_go("1.99.0", now(), WEEK, &get).unwrap();
        assert!(
            findings[0]
                .to_string()
                .contains("go 1.99.0 is not on the Go module proxy")
        );
    }

    #[test]
    fn an_unreadable_proxy_answer_is_an_error() {
        let failing = |_: &str| Err("connection refused".to_string());
        let error = compare_go("1.27.5", now(), WEEK, &failing).unwrap_err();
        assert!(error.to_string().contains("connection refused"), "{error}");
        let no_time = |url: &str| {
            Ok(if url.ends_with("/list") {
                "v0.0.1-go1.27.5.linux-amd64".to_string()
            } else {
                "{}".to_string()
            })
        };
        assert!(
            compare_go("1.27.5", now(), WEEK, &no_time)
                .unwrap_err()
                .to_string()
                .contains("no `Time`")
        );
        let bad_json = |url: &str| {
            Ok(if url.ends_with("/list") {
                "v0.0.1-go1.27.5.linux-amd64".to_string()
            } else {
                "nope".to_string()
            })
        };
        assert!(compare_go("1.27.5", now(), WEEK, &bad_json).is_err());
    }
}
