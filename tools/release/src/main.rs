//! Keeps CHANGELOG.md and the version number in step. One version a day:
//! the first change of a day starts a new version, later ones join it. Once a day's
//! version is out, changes go into the next day's instead, so none are left behind.
use std::{env, fs, process::{exit, Command}, time::SystemTime};

const KINDS: [&str; 5] = ["Added", "Changed", "Fixed", "Removed", "Security"];
const HELP: &str = "Usage:
  cargo run -p release -- add <Added|Changed|Fixed|Removed|Security> \"What changed\"
  cargo run -p release -- check      Check the changelog and version agree
  cargo run -p release -- version    Print the version
  cargo run -p release -- notes      Print the newest version's notes";

struct Entry {
    version: [u32; 3],
    date: String,
    start: usize,
    end: usize,
}

fn show(v: [u32; 3]) -> String {
    format!("{}.{}.{}", v[0], v[1], v[2])
}

fn parse_version(s: &str) -> Option<[u32; 3]> {
    let p: Vec<u32> = s.split('.').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    p.try_into().ok()
}

fn valid_date(d: &str) -> bool {
    let p: Vec<u32> = d.split('-').filter_map(|x| x.parse().ok()).collect();
    d.len() == 10 && p.len() == 3 && p[0] >= 2026 && (1..=12).contains(&p[1]) && (1..=31).contains(&p[2])
}

/// Every "## [1.2.3] - 2026-01-31" section, newest first.
fn entries(log: &str) -> Result<Vec<Entry>, String> {
    let mut out: Vec<Entry> = vec![];
    let mut at = 0;
    for line in log.split_inclusive('\n') {
        if let Some(rest) = line.strip_prefix("## ") {
            let bad = || format!("This heading should look like \"## [1.2.3] - 2026-01-31\": {}", line.trim());
            let (v, d) = rest.trim().strip_prefix('[').and_then(|r| r.split_once("] - ")).ok_or_else(bad)?;
            let version = parse_version(v).ok_or_else(bad)?;
            if !valid_date(d) {
                return Err(bad());
            }
            if let Some(last) = out.last_mut() {
                last.end = at;
            }
            out.push(Entry { version, date: d.into(), start: at, end: log.len() });
        }
        at += line.len();
    }
    Ok(out)
}

fn check(log: &str, version: &str) -> Result<(), String> {
    let all = entries(log)?;
    let newest = all.first().ok_or("CHANGELOG.md has no versions yet")?;
    for w in all.windows(2) {
        if w[0].date == w[1].date {
            return Err(format!("{} has two versions. Keep one version a day and add to it.", w[0].date));
        }
        if w[0].date < w[1].date || w[0].version <= w[1].version {
            return Err(format!("{} and {} are out of order", show(w[0].version), show(w[1].version)));
        }
    }
    if show(newest.version) != version {
        return Err(format!("Cargo.toml says {version} but the changelog's newest is {}", show(newest.version)));
    }
    if !notes(log, newest).lines().any(|l| l.starts_with("- ")) {
        return Err(format!("{version} has no notes in the changelog"));
    }
    Ok(())
}

fn notes<'a>(log: &'a str, e: &Entry) -> &'a str {
    log[e.start..e.end].split_once('\n').map_or("", |x| x.1).trim()
}

/// Returns the new changelog and the version it now starts with. `today` counts days
/// from 1970, and `released` says whether the newest version is already out.
fn add(log: &str, kind: &str, text: &str, today: i64, released: bool) -> Result<(String, String), String> {
    let all = entries(log)?;
    let item = format!("- {}\n", text.trim());
    let newest = all.first();
    if let Some(e) = newest.filter(|e| !released && e.date >= date_from_days(today)) {
        let section = &log[e.start..e.end];
        let heading = format!("### {kind}\n");
        let new = if let Some(i) = section.find(&heading) {
            // Join the end of that list.
            let body = i + heading.len();
            let stop = section[body..].find("\n### ").map_or(section.len(), |n| body + n);
            format!("{}\n{item}{}{}", section[..stop].trim_end(), if stop == section.len() { "\n" } else { "" }, &section[stop..])
        } else {
            // New lists go before "Try it", which stays last.
            let stop = section.find("### Try it").unwrap_or(section.len());
            let tail = &section[stop..];
            format!("{}\n\n{heading}\n{item}\n{tail}", section[..stop].trim_end())
        };
        return Ok((format!("{}{new}{}", &log[..e.start], &log[e.end..]), show(e.version)));
    }
    let version = newest.map_or([0, 1, 0], |e| [e.version[0], e.version[1], e.version[2] + 1]);
    let at = newest.map_or(log.len(), |e| e.start);
    // Today, or the first day without a version.
    let date = (today..).map(date_from_days).find(|d| newest.is_none_or(|e| *d > e.date)).unwrap();
    let section = format!("## [{}] - {date}\n\n### {kind}\n\n{item}\n", show(version));
    Ok((format!("{}{section}{}", &log[..at], &log[at..]), show(version)))
}

/// The version line straight after the songlight package name.
fn set_version(text: &str, new: &str) -> Option<String> {
    let start = text.find("name = \"songlight\"")?;
    let v = start + text[start..].find("version = \"")? + "version = \"".len();
    let end = v + text[v..].find('"')?;
    Some(format!("{}{new}{}", &text[..v], &text[end..]))
}

fn get_version(text: &str) -> Option<&str> {
    let start = text.find("name = \"songlight\"")?;
    text[start..].split("version = \"").nth(1)?.split('"').next()
}

/// Today in UTC, in days since 1970.
fn today() -> i64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs() / 86400) as i64
}

/// Whether a version is out. Asks GitHub, because a copy of the repository often lacks the newest tags.
fn is_released(version: &str) -> Result<bool, String> {
    let git = |args: &[&str]| Command::new("git").args(args).env("GIT_TERMINAL_PROMPT", "0").output().map_err(|e| format!("Could not run git: {e}"));
    let tag = format!("v{version}");
    let asked = git(&["ls-remote", "--tags", "origin", &format!("refs/tags/{tag}")])?;
    if asked.status.success() {
        return Ok(!asked.stdout.is_empty());
    }
    eprintln!("Could not ask GitHub whether {version} is out, so going by the tags here.");
    Ok(!git(&["tag", "--list", &tag])?.stdout.is_empty())
}

fn date_from_days(days: i64) -> String {
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{:02}", doy - (153 * mp + 2) / 5 + 1)
}

fn read(path: &str) -> Result<String, String> {
    fs::read_to_string(path).map(|s| s.replace("\r\n", "\n")).map_err(|e| format!("{path}: {e}"))
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let log = read("CHANGELOG.md")?;
    let toml = read("Cargo.toml")?;
    let version = get_version(&toml).ok_or("Cargo.toml has no version")?;
    match args[..] {
        ["add", kind, text] if KINDS.contains(&kind) && !text.trim().is_empty() => {
            let newest = entries(&log)?.first().map(|e| show(e.version));
            let released = newest.map_or(Ok(false), |v| is_released(&v))?;
            let (new, v) = add(&log, kind, text, today(), released)?;
            let lock = read("Cargo.lock")?;
            let toml = set_version(&toml, &v).ok_or("Cargo.toml has no version")?;
            let lock = set_version(&lock, &v).ok_or("Cargo.lock has no songlight entry")?;
            check(&new, &v)?;
            for (path, text) in [("CHANGELOG.md", new), ("Cargo.toml", toml), ("Cargo.lock", lock)] {
                fs::write(path, text).map_err(|e| format!("{path}: {e}"))?;
            }
            println!("Added to {v}");
        }
        ["check"] => {
            check(&log, version)?;
            println!("{version} is ready");
        }
        ["version"] => println!("{version}"),
        ["notes"] => println!("{}", notes(&log, entries(&log)?.first().ok_or("No versions yet")?)),
        _ => return Err(HELP.into()),
    }
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const LOG: &str = "# Changelog\n\n## [0.1.1] - 2026-12-27\n\n### Added\n\n- One.\n\n### Try it\n\n- Try one.\n\n## [0.1.0] - 2026-12-26\n\n### Added\n\n- First.\n";

    const TODAY: i64 = 20_814; // 2026-12-27

    #[test]
    fn same_day_joins_and_a_new_day_starts_a_version() {
        let (a, v) = add(LOG, "Added", "Two.", TODAY, false).unwrap();
        assert_eq!(v, "0.1.1");
        assert!(a.contains("- One.\n- Two.\n\n### Try it"), "{a}");
        let (b, _) = add(&a, "Fixed", "Three.", TODAY, false).unwrap();
        assert!(b.contains("- Two.\n\n### Fixed\n\n- Three.\n\n### Try it"), "{b}");
        let (c, v) = add(&b, "Changed", "Four.", TODAY + 1, false).unwrap();
        assert_eq!(v, "0.1.2");
        assert!(c.contains("# Changelog\n\n## [0.1.2] - 2026-12-28\n\n### Changed\n\n- Four.\n\n## [0.1.1]"), "{c}");
        check(&c, "0.1.2").unwrap();
        assert!(c.ends_with("- First.\n"));
    }

    #[test]
    fn changes_after_a_release_wait_for_the_next_day() {
        let (a, v) = add(LOG, "Fixed", "Late.", TODAY, true).unwrap();
        assert_eq!(v, "0.1.2");
        assert!(a.contains("## [0.1.2] - 2026-12-28\n\n### Fixed\n\n- Late.\n\n## [0.1.1]"), "{a}");
        check(&a, "0.1.2").unwrap();
        // More changes that evening, and the next day, join it.
        for day in [TODAY, TODAY + 1] {
            let (b, v) = add(&a, "Fixed", "Later.", day, false).unwrap();
            assert_eq!(v, "0.1.2");
            assert!(b.contains("- Late.\n- Later.\n"), "{b}");
        }
        // Released days ago: today's date, not the day after the release.
        assert!(add(LOG, "Fixed", "New.", TODAY + 5, true).unwrap().0.contains("## [0.1.2] - 2027-01-01"));
    }

    #[test]
    fn mistakes_are_caught() {
        check(LOG, "0.1.1").unwrap();
        assert!(check(LOG, "0.1.0").is_err());
        assert!(check(&LOG.replace("12-27", "12-26"), "0.1.1").unwrap_err().contains("two versions"));
        assert!(check(&LOG.replace("- 2026-12-27", "today"), "0.1.1").is_err());
        assert!(check(&LOG.replace("0.1.0", "0.2.0"), "0.1.1").is_err());
    }

    #[test]
    fn dates_and_versions() {
        assert_eq!(date_from_days(0), "1970-01-01");
        assert_eq!(date_from_days(20_813), "2026-12-26");
        assert_eq!(date_from_days(21_244), "2028-03-01");
        let t = "[package]\nname = \"songlight\"\nversion = \"0.1.0\"\n[dep]\nversion = \"9\"\n";
        assert_eq!(get_version(&set_version(t, "0.1.1").unwrap()), Some("0.1.1"));
    }
}
