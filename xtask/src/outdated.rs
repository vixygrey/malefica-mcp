//! Reports pinned tools that have fallen behind crates.io, the Go module proxy, the
//! npm registry, or GitHub releases, and pinned language toolchains that have fallen
//! behind their release channel. A program pinned by git commit is also reported when
//! its release tag no longer names that commit, and when it reaches crates.io.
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
use crate::tools::{self, Download, DownloadPin, GitPin, GitTool, GoTool, Releases, Tool};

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
    for pin in tools::git_pins(root)? {
        // `[git-tools]` accepts only programs xtask knows.
        if let Some(git) = tools::git_tool(&pin.name) {
            findings.extend(compare_git_tool(git, &pin, now, cooldown, &curl)?);
        }
    }
    for tool in tools::go_pins(root)? {
        // `[go-tools]` accepts only programs xtask knows.
        if let Some(go) = tools::go_tool(&tool.name) {
            findings.extend(compare_go_tool(go, &tool.version, now, cooldown, &curl)?);
        }
    }
    for pin in tools::download_pins(root)? {
        // `[downloads]` accepts only files xtask knows.
        if let Some(download) = tools::download(&pin.name) {
            findings.extend(compare_download(download, &pin, now, cooldown, &curl)?);
        }
    }
    for toolchain in tools::toolchains(root)? {
        // `[toolchains]` accepts only names xtask can check.
        match toolchain.name.as_str() {
            "go" => findings.extend(compare_go(&toolchain.version, now, cooldown, &curl)?),
            "node" => findings.extend(compare_node(&toolchain.version, now, cooldown, &curl)?),
            "rust-nightly" => {
                findings.extend(compare_nightly(&toolchain.version, now, cooldown, &curl)?);
            }
            _ => {}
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

/// Findings for one `[downloads]` pin, against the releases where its file is
/// published.
fn compare_download(
    download: &Download,
    pin: &DownloadPin,
    now: Timestamp,
    cooldown: SignedDuration,
    get: &impl Fn(&str) -> Result<String, String>,
) -> Result<Vec<Finding>, XtaskError> {
    let source = |reason: String| XtaskError::Registry {
        tool: download.name.to_string(),
        reason,
    };
    let plain = pattern(r"^v?(\d+)\.(\d+)\.(\d+)$")?;
    let version = |text: &str| -> Result<Option<(u64, u64, u64)>, XtaskError> {
        let Some(caps) = plain.captures(text) else {
            return Ok(None);
        };
        let part = |index: usize| {
            caps[index]
                .parse::<u64>()
                .map_err(|e| source(e.to_string()))
        };
        Ok(Some((part(1)?, part(2)?, part(3)?)))
    };
    let timestamp = |text: Option<&str>, release: &str| {
        text.ok_or_else(|| source(format!("{release} has no publish time")))?
            .parse::<Timestamp>()
            .map_err(|error| source(format!("{release}: {error}")))
    };
    let mut releases = Vec::new();
    let where_published = match download.releases {
        Releases::Npm { package } => {
            let record = get(&format!("https://registry.npmjs.org/{package}")).map_err(source)?;
            let json: serde_json::Value =
                serde_json::from_str(&record).map_err(|error| source(error.to_string()))?;
            let versions = json
                .get("versions")
                .and_then(serde_json::Value::as_object)
                .ok_or_else(|| source("the record has no `versions`".to_string()))?;
            for (text, entry) in versions {
                let Some(number) = version(text)? else {
                    continue;
                };
                let published = json
                    .get("time")
                    .and_then(|time| time.get(text))
                    .and_then(serde_json::Value::as_str);
                releases.push(Release {
                    version: number,
                    text: text.clone(),
                    yanked: entry.get("deprecated").is_some(),
                    published: timestamp(published, text)?,
                });
            }
            "the npm registry"
        }
        Releases::GitHub { repository, asset } => {
            releases = github_releases(repository, Some(asset), get, &source)?;
            "GitHub releases"
        }
    };
    let key = format!("downloads.{}.version", download.name);
    Ok(judge(
        &Pin {
            name: download.name,
            version: &pin.version,
            key: &key,
            source: where_published,
            then: "set its `sha256` to the new release file's, run `cargo xtask install-tools`, and run the checks",
        },
        &releases,
        now,
        cooldown,
    ))
}

/// Findings for one `[git-tools]` pin: a newer release has cleared the cooldown, its
/// release tag names another commit than `rev`, or it is on crates.io now, so its pin
/// belongs in `[tools]`.
fn compare_git_tool(
    tool: &GitTool,
    pin: &GitPin,
    now: Timestamp,
    cooldown: SignedDuration,
    get: &impl Fn(&str) -> Result<String, String>,
) -> Result<Vec<Finding>, XtaskError> {
    let source = |reason: String| XtaskError::Registry {
        tool: tool.name.to_string(),
        reason,
    };
    let location = "xtask/tools.toml";
    let releases = github_releases(tool.repository, None, get, &source)?;
    let key = format!("git-tools.{}.version", tool.name);
    let mut findings = judge(
        &Pin {
            name: tool.name,
            version: &pin.version,
            key: &key,
            source: "GitHub releases",
            then: "set its `rev` to the full commit the release's tag names, run `cargo xtask install-tools`, and run the checks",
        },
        &releases,
        now,
        cooldown,
    );
    let tag = format!("v{}", pin.version);
    let commit = get(&format!(
        "https://api.github.com/repos/{}/commits/{tag}",
        tool.repository
    ))
    .map_err(source)?;
    let named = serde_json::from_str::<serde_json::Value>(&commit)
        .map_err(|error| source(error.to_string()))?
        .get("sha")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| source(format!("the answer for {tag} has no `sha`")))?;
    if named != pin.rev {
        findings.push(Finding::new(
            Check::Tools,
            location,
            format!(
                "{} {} is pinned to commit {}, but its tag {tag} names {named}",
                tool.name, pin.version, pin.rev
            ),
            format!(
                "find out why the tag moved before trusting it; if the release really is {named}, set `git-tools.{}.rev` to it",
                tool.name
            ),
        ));
    }
    let search = get(&format!(
        "https://crates.io/api/v1/crates?q={}&per_page=10",
        tool.name
    ))
    .map_err(source)?;
    let published = serde_json::from_str::<serde_json::Value>(&search)
        .map_err(|error| source(error.to_string()))?
        .get("crates")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| source("the crates.io search has no `crates` list".to_string()))?
        .iter()
        .any(|entry| entry.get("name").and_then(serde_json::Value::as_str) == Some(tool.name));
    if published {
        findings.push(Finding::new(
            Check::Tools,
            location,
            format!("{} is on crates.io now", tool.name),
            format!(
                "move its pin from [git-tools] to [tools] as `{} = \"<version>\"`, run `cargo xtask install-tools`, and run the checks",
                tool.name
            ),
        ));
    }
    Ok(findings)
}

/// The releases of the GitHub repository `repository`, as `owner/name`, tagged
/// `v<x.y.z>` or `<x.y.z>`, skipping drafts and pre-releases, and, when `asset` names a
/// file with `{}` for the version, releases that do not carry it.
fn github_releases(
    repository: &str,
    asset: Option<&str>,
    get: &impl Fn(&str) -> Result<String, String>,
    source: &impl Fn(String) -> XtaskError,
) -> Result<Vec<Release>, XtaskError> {
    let plain = pattern(r"^v?(\d+)\.(\d+)\.(\d+)$")?;
    let list = get(&format!(
        "https://api.github.com/repos/{repository}/releases?per_page=100"
    ))
    .map_err(source)?;
    let json: serde_json::Value =
        serde_json::from_str(&list).map_err(|error| source(error.to_string()))?;
    let entries = json
        .as_array()
        .ok_or_else(|| source("the releases are not a list".to_string()))?;
    let mut releases = Vec::new();
    for entry in entries {
        let flag = |key: &str| entry.get(key).and_then(serde_json::Value::as_bool);
        let tag = entry
            .get("tag_name")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| source("a release has no `tag_name`".to_string()))?;
        let Some(caps) = plain.captures(tag) else {
            continue;
        };
        let part = |index: usize| {
            caps[index]
                .parse::<u64>()
                .map_err(|e| source(e.to_string()))
        };
        let number = (part(1)?, part(2)?, part(3)?);
        let text = tag.trim_start_matches('v').to_string();
        let carries = asset.is_none_or(|asset| {
            let file = asset.replace("{}", &text);
            entry
                .get("assets")
                .and_then(serde_json::Value::as_array)
                .is_some_and(|assets| {
                    assets.iter().any(|item| {
                        item.get("name").and_then(serde_json::Value::as_str) == Some(&file)
                    })
                })
        });
        if flag("draft") == Some(true) || flag("prerelease") == Some(true) || !carries {
            continue;
        }
        let published = entry
            .get("published_at")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| source(format!("{text} has no publish time")))?
            .parse::<Timestamp>()
            .map_err(|error| source(format!("{text}: {error}")))?;
        releases.push(Release {
            version: number,
            published,
            text,
            yanked: false,
        });
    }
    Ok(releases)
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

/// Node's release index: every release, with its date and its long-term support
/// line, if any.
const NODE_INDEX: &str = "https://nodejs.org/dist/index.json";

/// Findings for the Node pin, against Node's long-term support releases. Only those
/// are candidates, so a current or pre-release line never becomes the pin.
fn compare_node(
    pinned: &str,
    now: Timestamp,
    cooldown: SignedDuration,
    get: &impl Fn(&str) -> Result<String, String>,
) -> Result<Vec<Finding>, XtaskError> {
    let index = |reason: String| XtaskError::Registry {
        tool: "node".to_string(),
        reason,
    };
    let text = get(NODE_INDEX).map_err(index)?;
    let json: serde_json::Value =
        serde_json::from_str(&text).map_err(|error| index(error.to_string()))?;
    let entries = json
        .as_array()
        .ok_or_else(|| index("the index is not a list of releases".to_string()))?;
    let plain = pattern(r"^v(\d+)\.(\d+)\.(\d+)$")?;
    let mut releases = Vec::new();
    for entry in entries {
        let field = |key: &str| entry.get(key).and_then(serde_json::Value::as_str);
        let version =
            field("version").ok_or_else(|| index("a release has no `version`".to_string()))?;
        // `lts` is `false` outside a long-term support line, and the line's name in it.
        let long_term = entry.get("lts").is_some_and(serde_json::Value::is_string);
        let Some(caps) = plain.captures(version).filter(|_| long_term) else {
            continue;
        };
        let part = |at: usize| caps[at].parse::<u64>().map_err(|e| index(e.to_string()));
        // The index gives a release's UTC date; it counts as published at midnight.
        let date = field("date").ok_or_else(|| index(format!("{version} has no `date`")))?;
        let published = format!("{date}T00:00:00Z")
            .parse::<Timestamp>()
            .map_err(|error| index(format!("{version}: {error}")))?;
        releases.push(Release {
            version: (part(1)?, part(2)?, part(3)?),
            text: version.trim_start_matches('v').to_string(),
            yanked: false,
            published,
        });
    }
    Ok(judge(
        &Pin {
            name: "node",
            version: pinned,
            key: "node",
            source: "Node's long-term support releases",
            then: "push, so CI installs it, and run the checks",
        },
        &releases,
        now,
        cooldown,
    ))
}

/// The Go module proxy, which publishes every version of a Go module with the time
/// it was published.
const MODULE_PROXY: &str = "https://proxy.golang.org";

/// Findings for one `[go-tools]` pin, against its module's releases on the Go
/// module proxy. Module paths of the programs xtask knows are lowercase, so they
/// need none of the proxy's case encoding.
fn compare_go_tool(
    tool: &GoTool,
    pinned: &str,
    now: Timestamp,
    cooldown: SignedDuration,
    get: &impl Fn(&str) -> Result<String, String>,
) -> Result<Vec<Finding>, XtaskError> {
    let proxy = |reason: String| XtaskError::Registry {
        tool: tool.name.to_string(),
        reason,
    };
    let base = format!("{MODULE_PROXY}/{}/@v", tool.module);
    let list = get(&format!("{base}/list")).map_err(proxy)?;
    let plain = pattern(r"^v(\d+)\.(\d+)\.(\d+)$")?;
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
        let info = get(&format!("{base}/v{text}.info")).map_err(proxy)?;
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
            name: tool.name,
            version: pinned,
            key: tool.name,
            source: "the Go module proxy",
            then: "run `cargo xtask install-tools`, and run the checks",
        },
        &releases,
        now,
        cooldown,
    ))
}

/// Where the Rust project publishes each nightly, under its date.
const NIGHTLY_DIST: &str = "https://static.rust-lang.org/dist";

/// How far the nightly pin may trail the newest nightly past the cooldown, in days.
/// A nightly comes out every day, so reporting every newer one would fail the weekly
/// job every week; fuzzing needs a recent nightly, not the latest.
const NIGHTLY_LAG_DAYS: i64 = 28;

/// How many days before the newest eligible date to look for a published nightly,
/// since a nightly is occasionally skipped.
const NIGHTLY_SEARCH_DAYS: i64 = 7;

/// Findings for the nightly pin: its date has no published nightly, or it trails the
/// newest nightly past the cooldown by more than [`NIGHTLY_LAG_DAYS`].
fn compare_nightly(
    pinned: &str,
    now: Timestamp,
    cooldown: SignedDuration,
    get: &impl Fn(&str) -> Result<String, String>,
) -> Result<Vec<Finding>, XtaskError> {
    let location = "xtask/tools.toml";
    let registry = |reason: String| XtaskError::Registry {
        tool: "rust-nightly".to_string(),
        reason,
    };
    let published = |date: &str| {
        get(&format!(
            "{NIGHTLY_DIST}/{date}/channel-rust-nightly.toml.sha256"
        ))
    };
    let pin: jiff::civil::Date = pinned
        .parse()
        .map_err(|error| registry(format!("`{pinned}` is not a date: {error}")))?;
    let then = "run `cargo xtask fuzz`, and push, so CI fuzzes with it";
    if let Err(reason) = published(pinned) {
        return Ok(vec![Finding::new(
            Check::Tools,
            location,
            format!("rust-nightly {pinned} is not a published nightly ({reason})"),
            format!("pin a date whose nightly exists, then {then}"),
        )]);
    }
    let past = now
        .checked_sub(cooldown)
        .map_err(|error| registry(error.to_string()))?;
    let eligible = jiff::tz::TimeZone::UTC.to_datetime(past).date();
    let lag = pin
        .duration_until(eligible)
        .as_hours()
        .div_euclid(HOURS_PER_DAY);
    if lag <= NIGHTLY_LAG_DAYS {
        return Ok(Vec::new());
    }
    for back in 0..NIGHTLY_SEARCH_DAYS {
        let found = eligible
            .checked_sub(jiff::Span::new().days(back))
            .map_err(|error| registry(error.to_string()))?;
        let date = found.to_string();
        if published(&date).is_ok() {
            let behind = pin
                .duration_until(found)
                .as_hours()
                .div_euclid(HOURS_PER_DAY);
            return Ok(vec![Finding::new(
                Check::Tools,
                location,
                format!(
                    "rust-nightly is pinned to {pinned}, {behind} days before {date}, the newest nightly that has been out for at least {} days",
                    cooldown.as_hours() / HOURS_PER_DAY
                ),
                format!("set `rust-nightly` to \"{date}\" in xtask/tools.toml, {then}"),
            )]);
        }
    }
    Err(registry(format!(
        "no nightly was published in the {NIGHTLY_SEARCH_DAYS} days up to {eligible}"
    )))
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
        let root = &crate::workspace_root().unwrap();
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

    /// The Rust distribution server with nightlies on `dates`.
    fn dist(dates: &'static [&'static str]) -> impl Fn(&str) -> Result<String, String> {
        move |url: &str| {
            dates
                .iter()
                .find(|date| url.ends_with(&format!("/{date}/channel-rust-nightly.toml.sha256")))
                .map(|_| "0".repeat(64))
                .ok_or_else(|| format!("404 for {url}"))
        }
    }

    #[test]
    fn a_nightly_within_the_lag_passes() {
        // `now()` is 2026-12-12, so the newest eligible nightly is 2026-12-05.
        let get = dist(&["2026-11-07", "2026-12-05"]);
        assert!(
            compare_nightly("2026-11-07", now(), WEEK, &get)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn a_nightly_more_than_the_lag_behind_is_reported_with_a_published_date() {
        // 2026-12-05 was skipped, so the newest eligible published nightly is 2026-12-04.
        let get = dist(&["2026-11-06", "2026-12-04"]);
        let findings = compare_nightly("2026-11-06", now(), WEEK, &get).unwrap();
        assert_eq!(findings.len(), 1);
        let text = findings[0].to_string();
        assert!(
            text.contains("rust-nightly is pinned to 2026-11-06, 28 days before 2026-12-04"),
            "{text}"
        );
        assert!(
            text.contains("set `rust-nightly` to \"2026-12-04\""),
            "{text}"
        );
    }

    #[test]
    fn a_nightly_that_was_never_published_is_reported() {
        let get = dist(&["2026-12-05"]);
        let findings = compare_nightly("2026-12-06", now(), WEEK, &get).unwrap();
        assert!(
            findings[0]
                .to_string()
                .contains("rust-nightly 2026-12-06 is not a published nightly")
        );
    }

    #[test]
    fn a_week_with_no_nightly_is_an_error() {
        let get = dist(&["2026-10-01"]);
        let error = compare_nightly("2026-10-01", now(), WEEK, &get).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("no nightly was published in the 7 days up to 2026-12-05"),
            "{error}"
        );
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

    /// Node's release index with `releases`, each `(version, date, lts)`.
    fn node_index(
        releases: &'static [(&'static str, &'static str, Option<&'static str>)],
    ) -> impl Fn(&str) -> Result<String, String> {
        move |url: &str| {
            if url != NODE_INDEX {
                return Err(format!("404 for {url}"));
            }
            let entries: Vec<serde_json::Value> = releases
                .iter()
                .map(|(version, date, lts)| {
                    serde_json::json!({
                        "version": version,
                        "date": date,
                        "lts": lts.map_or(serde_json::Value::Bool(false), serde_json::Value::from),
                    })
                })
                .collect();
            Ok(serde_json::Value::Array(entries).to_string())
        }
    }

    #[test]
    fn a_node_pin_at_the_newest_cleared_long_term_release_passes() {
        let get = node_index(&[
            ("v27.0.0", "2026-11-01", None),
            ("v26.15.1", "2026-12-12", Some("Lithium")),
            ("v26.15.0", "2026-12-01", Some("Lithium")),
            ("v27.1.0-rc.1", "2026-11-20", None),
        ]);
        assert!(
            compare_node("26.15.0", now(), WEEK, &get)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn a_long_term_node_release_that_cleared_the_cooldown_is_reported() {
        let get = node_index(&[
            ("v27.0.0", "2026-11-01", None),
            ("v26.15.0", "2026-12-01", Some("Lithium")),
            ("v26.14.0", "2026-11-20", Some("Lithium")),
        ]);
        let findings = compare_node("26.14.0", now(), WEEK, &get).unwrap();
        assert_eq!(findings.len(), 1);
        let text = findings[0].to_string();
        assert!(
            text.contains("node is pinned to 26.14.0, but 26.15.0 has been out"),
            "{text}"
        );
        assert!(text.contains("set `node` to \"26.15.0\""), "{text}");
        let missing = compare_node("27.0.0", now(), WEEK, &get).unwrap();
        assert!(
            missing[0]
                .to_string()
                .contains("node 27.0.0 is not on Node's long-term support releases"),
            "{}",
            missing[0]
        );
    }

    #[test]
    fn an_unreadable_node_index_is_an_error() {
        for body in [
            "not json",
            "{}",
            "[{\"date\": \"2026-12-01\"}]",
            "[{\"version\": \"v26.1.0\", \"lts\": \"L\"}]",
        ] {
            let get = move |_: &str| Ok::<_, String>(body.to_string());
            assert!(compare_node("26.1.0", now(), WEEK, &get).is_err(), "{body}");
        }
        let down = |_: &str| Err::<String, _>("connection refused".to_string());
        assert!(compare_node("26.1.0", now(), WEEK, &down).is_err());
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

    /// The Go module proxy for actionlint, with `versions` published at the given
    /// times, and the URLs asked for.
    fn module_proxy<'a>(
        versions: &'static [(&'static str, &'static str)],
        asked: &'a std::cell::RefCell<Vec<String>>,
    ) -> impl Fn(&str) -> Result<String, String> + 'a {
        move |url: &str| {
            asked.borrow_mut().push(url.to_string());
            let base = "https://proxy.golang.org/github.com/rhysd/actionlint/@v/";
            let rest = url
                .strip_prefix(base)
                .ok_or_else(|| format!("404 for {url}"))?;
            if rest == "list" {
                let mut list: Vec<String> = versions.iter().map(|(v, _)| format!("v{v}")).collect();
                list.push("v1.8.0-rc.1".to_string());
                return Ok(list.join("\n"));
            }
            versions
                .iter()
                .find(|(v, _)| rest == format!("v{v}.info"))
                .map(|(v, time)| format!("{{\"Version\":\"v{v}\",\"Time\":\"{time}\"}}"))
                .ok_or_else(|| format!("404 for {url}"))
        }
    }

    fn actionlint() -> &'static GoTool {
        tools::go_tool("actionlint").unwrap()
    }

    #[test]
    fn a_go_tool_at_the_newest_cleared_release_passes_and_skips_older_ones() {
        let asked = std::cell::RefCell::new(Vec::new());
        let get = module_proxy(
            &[
                ("1.7.11", "2026-02-14T00:00:00Z"),
                ("1.7.12", "2026-03-30T00:00:00Z"),
                ("1.7.13", "2026-12-10T00:00:00Z"),
            ],
            &asked,
        );
        assert!(
            compare_go_tool(actionlint(), "1.7.12", now(), WEEK, &get)
                .unwrap()
                .is_empty()
        );
        assert!(
            !asked.borrow().iter().any(|url| url.contains("v1.7.11")),
            "{asked:?}"
        );
    }

    #[test]
    fn a_go_tool_release_that_cleared_the_cooldown_is_reported() {
        let asked = std::cell::RefCell::new(Vec::new());
        let get = module_proxy(
            &[
                ("1.7.12", "2026-03-30T00:00:00Z"),
                ("1.7.13", "2026-12-01T00:00:00Z"),
            ],
            &asked,
        );
        let findings = compare_go_tool(actionlint(), "1.7.12", now(), WEEK, &get).unwrap();
        assert_eq!(findings.len(), 1);
        let text = findings[0].to_string();
        assert!(
            text.contains("actionlint is pinned to 1.7.12, but 1.7.13 has been out"),
            "{text}"
        );
        assert!(text.contains("set `actionlint` to \"1.7.13\""), "{text}");
        let unknown = compare_go_tool(actionlint(), "9.9.9", now(), WEEK, &get).unwrap();
        assert!(
            unknown[0]
                .to_string()
                .contains("actionlint 9.9.9 is not on the Go module proxy")
        );
    }

    #[test]
    fn an_unreadable_module_proxy_answer_is_an_error() {
        for answer in ["not json", "{}", r#"{"Time":"yesterday"}"#] {
            let get = |url: &str| {
                if url.ends_with("/list") {
                    Ok("v1.7.12".to_string())
                } else {
                    Ok(answer.to_string())
                }
            };
            let error = compare_go_tool(actionlint(), "1.7.12", now(), WEEK, &get).unwrap_err();
            assert!(matches!(error, XtaskError::Registry { .. }), "{answer}");
        }
        let down = |_: &str| Err("connection refused".to_string());
        let error = compare_go_tool(actionlint(), "1.7.12", now(), WEEK, &down).unwrap_err();
        assert!(error.to_string().contains("connection refused"), "{error}");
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

    fn download_pin(name: &str, version: &str) -> DownloadPin {
        DownloadPin {
            name: name.to_string(),
            version: version.to_string(),
            sha256: "a".repeat(64),
        }
    }

    #[test]
    fn an_npm_download_is_compared_with_the_registry() {
        let record = serde_json::json!({
            "versions": {
                "9.1.6": {},
                "9.1.7": {},
                "9.2.0": {},
                "10.0.0-beta.1": {},
                "9.3.0": {"deprecated": "broken"},
            },
            "time": {
                "9.1.6": "2024-09-01T00:00:00Z",
                "9.1.7": "2024-11-18T15:28:26.026Z",
                "9.2.0": "2026-12-01T00:00:00Z",
                "10.0.0-beta.1": "2026-11-01T00:00:00Z",
                "9.3.0": "2026-11-02T00:00:00Z",
            },
        })
        .to_string();
        let get = |url: &str| {
            assert_eq!(url, "https://registry.npmjs.org/husky");
            Ok(record.clone())
        };
        let husky = tools::download("husky").unwrap();
        let findings =
            compare_download(husky, &download_pin("husky", "9.1.7"), now(), WEEK, &get).unwrap();
        assert_eq!(findings.len(), 1);
        let text = findings[0].to_string();
        assert!(
            text.contains("husky is pinned to 9.1.7, but 9.2.0 has been out"),
            "{text}"
        );
        assert!(
            text.contains("set `downloads.husky.version` to \"9.2.0\""),
            "{text}"
        );
        assert!(
            text.contains("set its `sha256` to the new release file's"),
            "{text}"
        );
        let current =
            compare_download(husky, &download_pin("husky", "9.2.0"), now(), WEEK, &get).unwrap();
        assert!(current.is_empty(), "{current:?}");
        let gone =
            compare_download(husky, &download_pin("husky", "9.3.0"), now(), WEEK, &get).unwrap();
        assert!(
            gone[0]
                .to_string()
                .contains("husky 9.3.0 was yanked from the npm registry")
        );
    }

    #[test]
    fn a_github_download_counts_only_releases_that_carry_the_file() {
        let release = |tag: &str, published: &str, asset: &str, prerelease: bool| {
            serde_json::json!({
                "tag_name": tag,
                "published_at": published,
                "draft": false,
                "prerelease": prerelease,
                "assets": [{"name": asset}],
            })
        };
        let list = serde_json::json!([
            release(
                "v4.7.0",
                "2026-10-13T15:35:39Z",
                "pre-commit-4.7.0.pyz",
                false
            ),
            release(
                "v4.8.0",
                "2026-11-20T00:00:00Z",
                "pre-commit-4.8.0.tar.gz",
                false
            ),
            release(
                "v4.9.0",
                "2026-11-21T00:00:00Z",
                "pre-commit-4.9.0.pyz",
                true
            ),
            release(
                "nightly",
                "2026-11-22T00:00:00Z",
                "pre-commit-nightly.pyz",
                false
            ),
        ])
        .to_string();
        let get = |url: &str| {
            assert_eq!(
                url,
                "https://api.github.com/repos/pre-commit/pre-commit/releases?per_page=100"
            );
            Ok(list.clone())
        };
        let pre_commit = tools::download("pre-commit").unwrap();
        let pin = download_pin("pre-commit", "4.7.0");
        assert!(
            compare_download(pre_commit, &pin, now(), WEEK, &get)
                .unwrap()
                .is_empty()
        );
        let unknown = compare_download(
            pre_commit,
            &download_pin("pre-commit", "4.8.0"),
            now(),
            WEEK,
            &get,
        )
        .unwrap();
        assert!(
            unknown[0]
                .to_string()
                .contains("pre-commit 4.8.0 is not on GitHub releases"),
            "{}",
            unknown[0]
        );
    }

    #[test]
    fn unreadable_download_releases_are_errors() {
        let husky = tools::download("husky").unwrap();
        let pre_commit = tools::download("pre-commit").unwrap();
        let pin = download_pin("husky", "9.1.7");
        for (download, answer) in [
            (husky, "not json"),
            (husky, "{}"),
            (husky, r#"{"versions": {"9.1.7": {}}, "time": {}}"#),
            (
                husky,
                r#"{"versions": {"9.1.7": {}}, "time": {"9.1.7": "yesterday"}}"#,
            ),
            (pre_commit, "{}"),
            (pre_commit, r#"[{"published_at": "2026-01-01T00:00:00Z"}]"#),
        ] {
            let get = |_: &str| Ok(answer.to_string());
            let error = compare_download(download, &pin, now(), WEEK, &get).unwrap_err();
            assert!(
                matches!(error, XtaskError::Registry { .. }),
                "{answer}: {error}"
            );
        }
        let failing = |_: &str| Err("offline".to_string());
        assert!(compare_download(husky, &pin, now(), WEEK, &failing).is_err());
    }

    fn hedgewitch_pin(version: &str, rev: &str) -> GitPin {
        GitPin {
            name: "hedgewitch".to_string(),
            version: version.to_string(),
            rev: rev.to_string(),
        }
    }

    const REV: &str = "f6351a0302d96efb407145d917e72889d17c8140";

    /// Answers for hedgewitch's releases, its tag's commit, and a crates.io search.
    fn hedgewitch_answers<'a>(
        releases: &'a str,
        tagged: &'a str,
        crates: &'a str,
    ) -> impl Fn(&str) -> Result<String, String> + 'a {
        move |url: &str| match url {
            "https://api.github.com/repos/vixygrey/hedgewitch/releases?per_page=100" => {
                Ok(releases.to_string())
            }
            "https://api.github.com/repos/vixygrey/hedgewitch/commits/v0.3.0" => {
                Ok(format!(r#"{{"sha": "{tagged}"}}"#))
            }
            "https://crates.io/api/v1/crates?q=hedgewitch&per_page=10" => Ok(crates.to_string()),
            other => Err(format!("unexpected {other}")),
        }
    }

    #[test]
    fn a_git_tool_at_its_newest_release_and_tagged_commit_passes() {
        let releases = r#"[{"tag_name": "v0.3.0", "published_at": "2026-11-01T00:00:00Z", "draft": false, "prerelease": false},
                           {"tag_name": "v0.4.0", "published_at": "2026-12-10T00:00:00Z", "draft": false, "prerelease": false}]"#;
        let get = hedgewitch_answers(
            releases,
            REV,
            r#"{"crates": [{"name": "hedgewitch-extra"}]}"#,
        );
        let hedgewitch = tools::git_tool("hedgewitch").unwrap();
        let findings =
            compare_git_tool(hedgewitch, &hedgewitch_pin("0.3.0", REV), now(), WEEK, &get).unwrap();
        assert!(findings.is_empty(), "{findings:?}");
    }

    #[test]
    fn a_git_tool_behind_moved_or_on_crates_io_is_reported() {
        let releases = r#"[{"tag_name": "v0.3.0", "published_at": "2026-11-01T00:00:00Z", "draft": false, "prerelease": false},
                           {"tag_name": "v0.4.0", "published_at": "2026-12-01T00:00:00Z", "draft": false, "prerelease": false}]"#;
        let moved = "0000000000000000000000000000000000000000";
        let get = hedgewitch_answers(releases, moved, r#"{"crates": [{"name": "hedgewitch"}]}"#);
        let hedgewitch = tools::git_tool("hedgewitch").unwrap();
        let findings: Vec<String> =
            compare_git_tool(hedgewitch, &hedgewitch_pin("0.3.0", REV), now(), WEEK, &get)
                .unwrap()
                .iter()
                .map(ToString::to_string)
                .collect();
        assert_eq!(findings.len(), 3, "{findings:?}");
        assert!(
            findings[0].contains("hedgewitch is pinned to 0.3.0, but 0.4.0"),
            "{}",
            findings[0]
        );
        assert!(findings[0].contains("set its `rev`"), "{}", findings[0]);
        assert!(
            findings[1].contains(&format!("its tag v0.3.0 names {moved}")),
            "{}",
            findings[1]
        );
        assert!(
            findings[2].contains("hedgewitch is on crates.io now"),
            "{}",
            findings[2]
        );
        assert!(
            findings[2].contains("from [git-tools] to [tools]"),
            "{}",
            findings[2]
        );
    }

    #[test]
    fn unreadable_git_tool_answers_are_errors() {
        let hedgewitch = tools::git_tool("hedgewitch").unwrap();
        let pin = hedgewitch_pin("0.3.0", REV);
        let releases = r#"[{"tag_name": "v0.3.0", "published_at": "2026-11-01T00:00:00Z"}]"#;
        let no_sha = |url: &str| {
            if url.contains("/commits/") {
                Ok("{}".to_string())
            } else {
                hedgewitch_answers(releases, REV, "{}")(url)
            }
        };
        for get in [
            &hedgewitch_answers("not json", REV, "{}") as &dyn Fn(&str) -> Result<String, String>,
            &hedgewitch_answers(releases, REV, "{}"),
            &no_sha,
        ] {
            let error = compare_git_tool(hedgewitch, &pin, now(), WEEK, &get).unwrap_err();
            assert!(matches!(error, XtaskError::Registry { .. }), "{error}");
        }
    }
}
