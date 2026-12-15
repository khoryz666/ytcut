//! Background daemon playback manager for ytcut.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process;

use anyhow::{Context, Result};

pub fn data_dir() -> Result<PathBuf> {
    let data = crate::native::store::data_dir();
    fs::create_dir_all(&data).with_context(|| format!("could not create {}", data.display()))?;
    Ok(data)
}

pub fn pid_file(data: &Path) -> PathBuf {
    data.join("ytcut.pid")
}

fn lock_file(data: &Path) -> PathBuf {
    data.join("ytcut-background.lock")
}

/// Held by the background player for as long as it runs. The process ID in
/// ytcut.pid is only trusted while someone holds this lock.
pub struct Alive {
    _lock: fs::File,
    pid_file: PathBuf,
}

impl Drop for Alive {
    fn drop(&mut self) {
        // A stale pid file is harmless: stop() ignores it once the lock is free.
        let _ = fs::remove_file(&self.pid_file);
    }
}

/// Mark this process as the background player.
pub fn mark_alive(data: &Path) -> Result<Alive> {
    let lock = fs::File::create(lock_file(data)).context("could not create the lock file")?;
    lock.try_lock()
        .map_err(|_| anyhow::anyhow!("another background player is running"))?;
    let pid_file = pid_file(data);
    fs::write(&pid_file, process::id().to_string()).context("could not write the pid file")?;
    Ok(Alive {
        _lock: lock,
        pid_file,
    })
}

/// The process ID of a living background player, if there is one.
fn running_pid(data: &Path) -> Option<i32> {
    let lock = fs::OpenOptions::new()
        .write(true)
        .open(lock_file(data))
        .ok()?;
    if lock.try_lock().is_ok() {
        // Nobody holds the lock, so whatever the pid file says is out of date.
        return None;
    }
    fs::read_to_string(pid_file(data)).ok()?.trim().parse().ok()
}

/// Signal the background player to stop. Returns true if a running process was terminated.
pub fn stop() -> Result<bool> {
    stop_in(&data_dir()?)
}

fn stop_in(data: &Path) -> Result<bool> {
    Ok(running_pid(data).is_some_and(kill_background))
}

#[cfg(unix)]
pub fn kill_background(pid: i32) -> bool {
    unsafe { libc::kill(pid, libc::SIGTERM) == 0 }
}

#[cfg(windows)]
pub fn kill_background(pid: i32) -> bool {
    std::process::Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/F"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[cfg(unix)]
pub fn spawn_detached(exe: &Path, args: &[String]) -> io::Result<()> {
    use std::os::unix::process::CommandExt;
    unsafe {
        std::process::Command::new(exe)
            .args(args)
            .env("YTCUT_DAEMON", "1")
            .stdin(process::Stdio::null())
            .stdout(process::Stdio::null())
            .stderr(process::Stdio::null())
            .pre_exec(|| {
                if libc::setsid() == -1 {
                    Err(io::Error::last_os_error())
                } else {
                    Ok(())
                }
            })
            .spawn()?;
    }
    Ok(())
}

#[cfg(windows)]
pub fn spawn_detached(exe: &Path, args: &[String]) -> io::Result<()> {
    use std::os::windows::process::CommandExt;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    std::process::Command::new(exe)
        .args(args)
        .env("YTCUT_DAEMON", "1")
        .stdin(process::Stdio::null())
        .stdout(process::Stdio::null())
        .stderr(process::Stdio::null())
        .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP)
        .spawn()?;
    Ok(())
}

/// Spawn the background playback daemon for the given tracks.
/// Keep playing without the interface, from the saved state.
pub fn spawn_resume(settings: &crate::app::Settings) -> Result<()> {
    let exe = std::env::current_exe().context("could not find this executable")?;
    let args = vec![
        "--out".to_string(),
        settings.library_dir.display().to_string(),
        "play".to_string(),
        "--resume".to_string(),
    ];
    spawn_detached(&exe, &args).context("could not start the background player")
}

/// Play `files` (or the whole folder) without the interface.
pub fn spawn_play(dir: &Path, files: &[PathBuf], shuffle: bool) -> Result<()> {
    let _ = stop();
    let exe = std::env::current_exe().context("could not find this executable")?;
    let mut args = vec![
        "--out".to_string(),
        dir.display().to_string(),
        "play".to_string(),
    ];
    args.extend(files.iter().map(|f| f.display().to_string()));
    if shuffle {
        args.push("--shuffle".into());
    }
    spawn_detached(&exe, &args).context("could not start the background player")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_data(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ytcut-bg-{name}-{}", process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_pid_file_without_its_lock_is_ignored() {
        let data = temp_data("stale");
        // After a crash or reboot, this number may belong to an unrelated program.
        fs::write(pid_file(&data), "1").unwrap();
        assert_eq!(running_pid(&data), None);
        assert!(!stop_in(&data).unwrap());
        fs::remove_dir_all(&data).unwrap();
    }

    #[test]
    fn a_held_lock_makes_the_pid_trusted() {
        let data = temp_data("live");
        let alive = mark_alive(&data).unwrap();
        assert_eq!(running_pid(&data), Some(process::id() as i32));
        drop(alive);
        assert_eq!(running_pid(&data), None);
        fs::remove_dir_all(&data).unwrap();
    }
}
