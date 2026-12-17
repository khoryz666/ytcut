//! Whether a newer ytcut exists. ytcut never replaces itself: the package
//! manager that installed it does that, so the notice names its command.
//!
//! The check asks GitHub for the latest release at most once a day, in the
//! background, gives up after 3 seconds and says nothing when it fails.
//! `check_updates = false` in config.toml turns it off.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use semver::Version;

const RELEASES: &str = "https://github.com/khoryz666/ytcut/releases";
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// How this copy of ytcut was installed, which decides the notice.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Install {
    Cargo,
    /// Nix updates it; there is no check and no notice.
    Nix,
    Other,
}

/// Judged from where the program lives.
pub fn install_kind(exe: &Path, cargo_home: Option<&Path>, home: Option<&Path>) -> Install {
    if exe.starts_with("/nix/store") {
        return Install::Nix;
    }
    let cargo_bin = cargo_home
        .map(|c| c.join("bin"))
        .or_else(|| home.map(|h| h.join(".cargo").join("bin")));
    if cargo_bin.is_some_and(|b| exe.starts_with(b)) {
        Install::Cargo
    } else {
        Install::Other
    }
}

pub fn this_install() -> Install {
    let Ok(exe) = std::env::current_exe() else {
        return Install::Other;
    };
    let exe = fs::canonicalize(&exe).unwrap_or(exe);
    let cargo_home = std::env::var_os("CARGO_HOME").map(PathBuf::from);
    install_kind(&exe, cargo_home.as_deref(), dirs::home_dir().as_deref())
}

/// The notice for a newer version, or none.
pub fn notice(current: &Version, latest: &Version, install: Install) -> Option<String> {
    if latest <= current {
        return None;
    }
    match install {
        Install::Nix => None,
        Install::Cargo => Some(format!(
            "ytcut {latest} is out. Update with: cargo install ytcut --locked"
        )),
        Install::Other => Some(format!("ytcut {latest} is out: {RELEASES}")),
    }
}

/// How to update this copy, for `ytcut update` and `ytcut doctor`.
pub fn how_to_update(install: Install) -> String {
    match install {
        Install::Cargo => "cargo install ytcut --locked".into(),
        Install::Nix => "with Nix, the way ytcut was installed".into(),
        Install::Other => format!("download it from {RELEASES}"),
    }
}

/// The latest release's version, from where GitHub's "latest" link leads.
fn latest() -> Option<Version> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(3))
        .build();
    let resp = agent
        .get(&format!("{RELEASES}/latest"))
        .set("User-Agent", "ytcut")
        .call()
        .ok()?;
    let tag = resp.get_url().rsplit('/').next()?;
    Version::parse(tag.trim_start_matches('v')).ok()
}

/// The last check: when, and the version it found.
fn read_stamp(path: &Path) -> Option<(SystemTime, Option<Version>)> {
    let when = fs::metadata(path).ok()?.modified().ok()?;
    let text = fs::read_to_string(path).ok()?;
    Some((when, Version::parse(text.trim()).ok()))
}

/// The newest known version: from today's check, or asked now. Network
/// failures are silent and count as a check, so a broken network is asked
/// once a day too.
pub fn check(stamp: &Path, now: SystemTime) -> Option<Version> {
    if let Some((when, found)) = read_stamp(stamp) {
        if now.duration_since(when).is_ok_and(|age| age < DAY) {
            return found;
        }
    }
    let found = latest();
    if let Some(dir) = stamp.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let _ = fs::write(
        stamp,
        found.as_ref().map(|v| v.to_string()).unwrap_or_default(),
    );
    found
}

/// Check in the background; `tell` gets the notice if there is one.
pub fn check_background(enabled: bool, tell: impl FnOnce(String) + Send + 'static) {
    let install = this_install();
    if !enabled || install == Install::Nix {
        return;
    }
    let stamp = crate::native::store::cache_dir().join("update-check");
    std::thread::spawn(move || {
        let current = Version::parse(env!("CARGO_PKG_VERSION")).ok()?;
        let latest = check(&stamp, SystemTime::now())?;
        tell(notice(&current, &latest, install)?);
        Some(())
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> Version {
        Version::parse(s).unwrap()
    }

    #[test]
    fn the_notice_names_the_command_for_this_installation() {
        let home = Path::new("/home/a");
        let kind = |p: &str| install_kind(Path::new(p), None, Some(home));
        assert_eq!(kind("/home/a/.cargo/bin/ytcut"), Install::Cargo);
        assert_eq!(kind("/nix/store/abc-ytcut-0.5.0/bin/ytcut"), Install::Nix);
        assert_eq!(kind("/usr/local/bin/ytcut"), Install::Other);
        assert_eq!(
            install_kind(
                Path::new("/opt/cargo/bin/ytcut"),
                Some(Path::new("/opt/cargo")),
                Some(home)
            ),
            Install::Cargo
        );
        let (cur, new) = (v("0.5.0"), v("0.6.1"));
        assert_eq!(
            notice(&cur, &new, Install::Cargo).unwrap(),
            "ytcut 0.6.1 is out. Update with: cargo install ytcut --locked"
        );
        assert!(notice(&cur, &new, Install::Other)
            .unwrap()
            .ends_with("/releases"));
        assert_eq!(notice(&cur, &new, Install::Nix), None);
        assert_eq!(notice(&cur, &cur, Install::Cargo), None);
        assert_eq!(notice(&new, &cur, Install::Cargo), None);
    }

    #[test]
    fn a_check_from_today_is_not_repeated() {
        let dir = std::env::temp_dir().join(format!("ytcut-update-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let stamp = dir.join("update-check");
        fs::write(&stamp, "9.9.9").unwrap();
        // Written just now, so no request is made and the stored answer counts.
        assert_eq!(check(&stamp, SystemTime::now()), Some(v("9.9.9")));
        fs::write(&stamp, "").unwrap();
        assert_eq!(check(&stamp, SystemTime::now()), None);
        fs::remove_dir_all(&dir).unwrap();
    }
}
