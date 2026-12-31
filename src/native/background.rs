//! Starting the background player. Talking to it is in `control`; its
//! socket is also how ytcut knows whether it runs.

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

/// Keep playing without the interface, carrying on from `handover`, a
/// file the new player reads and removes.
pub fn spawn_handover(settings: &crate::app::Settings, handover: &Path) -> Result<()> {
    let exe = std::env::current_exe().context("could not find this executable")?;
    let args = vec![
        "--out".to_string(),
        settings.library_dir.display().to_string(),
        "play".to_string(),
        "--handover".to_string(),
        handover.display().to_string(),
    ];
    spawn_detached(&exe, &args).context("could not start the background player")
}

/// Build CLI arguments for spawning a background `play` process.
pub fn play_args(dir: &Path, files: &[PathBuf], shuffle: bool, start: Option<&str>) -> Vec<String> {
    let mut args = vec![
        "--out".to_string(),
        dir.display().to_string(),
        "play".to_string(),
    ];
    args.extend(files.iter().map(|f| f.display().to_string()));
    if shuffle {
        args.push("--shuffle".into());
    }
    if let Some(start) = start {
        args.push("--start".into());
        args.push(start.to_string());
    }
    args
}

/// Play `files` (or the whole folder) without the interface.
pub fn spawn_play(dir: &Path, files: &[PathBuf], shuffle: bool, start: Option<&str>) -> Result<()> {
    let exe = std::env::current_exe().context("could not find this executable")?;
    let args = play_args(dir, files, shuffle, start);
    spawn_detached(&exe, &args).context("could not start the background player")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn play_args_forwards_start_time_and_shuffle() {
        let dir = Path::new("/tmp/music");
        let files = vec![PathBuf::from("/tmp/music/a.m4a")];
        let args = play_args(dir, &files, true, Some("1:30"));
        assert_eq!(
            args,
            vec![
                "--out",
                "/tmp/music",
                "play",
                "/tmp/music/a.m4a",
                "--shuffle",
                "--start",
                "1:30"
            ]
        );
    }
}
