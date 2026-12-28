//! yt-dlp, ffmpeg and deno. A working copy on PATH comes first, ytcut's own
//! copy second. Missing ones are downloaded from their own releases, with
//! progress, and checked against the checksums published there; a program
//! only appears in place once complete. Where no official build exists for
//! this system, the person is told which package to install.

use std::ffi::{OsStr, OsString};
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};

use anyhow::{anyhow, bail, ensure, Context, Result};
use sha2::{Digest, Sha256};

use crate::app::Helper;

/// A release file: its URL, the URL of its checksums, and where the program is inside it.
#[derive(Clone, Debug, PartialEq)]
pub struct Asset {
    pub url: String,
    pub sums: String,
    /// The path of the program in the archive, or none when the file is the program.
    pub inside: Option<String>,
}

/// The official download of `name` for an operating system and processor,
/// as Rust names them, or none where its makers publish no build.
pub fn asset(name: &str, os: &str, arch: &str) -> Option<Asset> {
    const YT: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/";
    const FF: &str = "https://github.com/yt-dlp/FFmpeg-Builds/releases/download/latest/";
    const DENO: &str = "https://github.com/denoland/deno/releases/latest/download/";
    match name {
        "yt-dlp" => {
            let file = match (os, arch) {
                ("linux", "x86_64") => "yt-dlp_linux",
                ("linux", "aarch64") => "yt-dlp_linux_aarch64",
                ("macos", _) => "yt-dlp_macos",
                ("windows", "x86_64") => "yt-dlp.exe",
                ("windows", "aarch64") => "yt-dlp_arm64.exe",
                _ => return None,
            };
            Some(Asset {
                url: format!("{YT}{file}"),
                sums: format!("{YT}SHA2-256SUMS"),
                inside: None,
            })
        }
        "ffmpeg" => {
            let (build, ext, exe) = match (os, arch) {
                ("linux", "x86_64") => ("linux64", "tar.xz", ""),
                ("linux", "aarch64") => ("linuxarm64", "tar.xz", ""),
                ("windows", "x86_64") => ("win64", "zip", ".exe"),
                ("windows", "aarch64") => ("winarm64", "zip", ".exe"),
                _ => return None,
            };
            let dir = format!("ffmpeg-master-latest-{build}-gpl");
            Some(Asset {
                url: format!("{FF}{dir}.{ext}"),
                sums: format!("{FF}checksums.sha256"),
                inside: Some(format!("{dir}/bin/ffmpeg{exe}")),
            })
        }
        "deno" => {
            let target = match (os, arch) {
                ("linux", "x86_64") => "x86_64-unknown-linux-gnu",
                ("linux", "aarch64") => "aarch64-unknown-linux-gnu",
                ("macos", "x86_64") => "x86_64-apple-darwin",
                ("macos", "aarch64") => "aarch64-apple-darwin",
                ("windows", "x86_64") => "x86_64-pc-windows-msvc",
                ("windows", "aarch64") => "aarch64-pc-windows-msvc",
                _ => return None,
            };
            let url = format!("{DENO}deno-{target}.zip");
            Some(Asset {
                sums: format!("{url}.sha256sum"),
                url,
                inside: Some(if os == "windows" { "deno.exe" } else { "deno" }.into()),
            })
        }
        _ => None,
    }
}

/// The kind of system, for saying how to install a program.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum System {
    NixOs,
    Mac,
    Windows,
    OtherLinux,
}

pub fn system() -> System {
    if cfg!(target_os = "macos") {
        System::Mac
    } else if cfg!(windows) {
        System::Windows
    } else if Path::new("/etc/NIXOS").exists()
        || fs::read_to_string("/etc/os-release").is_ok_and(|t| t.lines().any(|l| l == "ID=nixos"))
    {
        System::NixOs
    } else {
        System::OtherLinux
    }
}

/// How to install `name` by hand on `sys`.
pub fn install_hint(name: &str, sys: System) -> String {
    match sys {
        System::NixOs => format!(
            "On NixOS, add the {name} package to your system or run: nix profile install nixpkgs#{name}"
        ),
        System::Mac => format!("Install it with Homebrew: brew install {name}"),
        System::Windows => {
            let id = match name {
                "yt-dlp" => "yt-dlp.yt-dlp",
                "ffmpeg" => "Gyan.FFmpeg",
                _ => "DenoLand.Deno",
            };
            format!("Install it with: winget install {id}")
        }
        System::OtherLinux => format!("Install {name} with your package manager"),
    }
}

#[derive(Clone, Debug)]
pub struct Tools {
    pub yt_dlp: PathBuf,
    pub ffmpeg: PathBuf,
    pub deno: PathBuf,
    /// yt-dlp is ytcut's own copy, which ytcut may update. A copy on PATH
    /// belongs to the system and is never touched.
    pub own_yt_dlp: bool,
}

/// The names the helpers are shown with.
pub const NAMES: [&str; 3] = ["yt-dlp", "ffmpeg", "deno"];

/// Where a helper was found.
#[derive(Clone, Debug, PartialEq)]
pub enum Found {
    /// A working copy on PATH.
    Path(PathBuf),
    /// ytcut's own working copy.
    Own(PathBuf),
    /// ytcut's own copy is there but does not start on this system.
    Broken(PathBuf),
    Missing,
}

impl Found {
    pub fn path(&self) -> Option<&Path> {
        match self {
            Found::Path(p) | Found::Own(p) => Some(p),
            _ => None,
        }
    }
}

/// Where each helper is: a working copy on PATH first, then ytcut's own
/// copy. `path` is the PATH to search, so that tests can pass their own.
pub fn find_in(dir: &Path, path: Option<&OsStr>) -> [Found; 3] {
    NAMES.map(|name| {
        if let Some(p) = find_on_path(name, path).filter(|p| version(p, name).is_some()) {
            return Found::Path(p);
        }
        let own = own_copy(dir, name);
        if !own.is_file() {
            Found::Missing
        } else if version(&own, name).is_some() {
            Found::Own(own)
        } else {
            Found::Broken(own)
        }
    })
}

fn find(dir: &Path) -> [Found; 3] {
    let path: Option<OsString> = std::env::var_os("PATH");
    find_in(dir, path.as_deref())
}

pub fn own_copy(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX))
}

/// The first line a program gives when asked its version, or none when it
/// does not start or fails, so that a broken copy is passed over.
pub fn version(path: &Path, name: &str) -> Option<String> {
    let flag = if name == "ffmpeg" {
        "-version"
    } else {
        "--version"
    };
    let out = Command::new(path)
        .arg(flag)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let first = text.lines().next().unwrap_or_default().trim();
    // "ffmpeg version 6.1.1 Copyright ..." and "deno 2.1.4 (stable, ...)".
    let words: Vec<&str> = first.split_whitespace().collect();
    Some(match words.as_slice() {
        ["ffmpeg", "version", v, ..] => v.to_string(),
        ["deno", v, ..] => v.to_string(),
        [v, ..] => v.to_string(),
        [] => "unknown version".into(),
    })
}

/// The helpers, when all of them are already there. Never uses the network.
pub fn ready(dir: &Path) -> Option<Tools> {
    let [y, f, d] = find(dir);
    let tools = Tools {
        own_yt_dlp: matches!(y, Found::Own(_)),
        yt_dlp: y.path()?.to_path_buf(),
        ffmpeg: f.path()?.to_path_buf(),
        deno: d.path()?.to_path_buf(),
    };
    Some(tools)
}

/// The helpers in `dir` or on PATH, downloading any that are missing.
/// `progress` gets the list of downloads each time it moves.
pub fn prepare(dir: &Path, progress: &mut dyn FnMut(&[Helper])) -> Result<Tools> {
    let ([yt_dlp, ffmpeg, deno], own) = get(dir, &NAMES, progress)?;
    Ok(Tools {
        yt_dlp,
        ffmpeg,
        deno,
        own_yt_dlp: own,
    })
}

/// ffmpeg, found the same way as for downloads. Never uses the network.
pub fn ffmpeg(dir: &Path) -> Option<PathBuf> {
    let [_, ffmpeg, _] = find(dir);
    ffmpeg.path().map(Path::to_path_buf)
}

/// ffmpeg alone, downloading it if it is missing; for cutting.
pub fn get_ffmpeg(dir: &Path, progress: &mut dyn FnMut(&[Helper])) -> Result<PathBuf> {
    let ([_, ffmpeg, _], _) = get(dir, &["ffmpeg"], progress)?;
    Ok(ffmpeg)
}

/// A helper that cannot be downloaded or does not start here, in words.
fn cannot_use(name: &str, broken: bool) -> anyhow::Error {
    let what = if broken {
        format!("{name} was downloaded but does not start on this system")
    } else {
        format!("there is no {name} download for this system")
    };
    anyhow!("{what}. {}, then try again", install_hint(name, system()))
}

/// The helpers named in `wanted`, downloading those that are missing. The
/// others are left as found, or empty. The flag tells whether yt-dlp is
/// ytcut's own copy.
fn get(
    dir: &Path,
    wanted: &[&str],
    progress: &mut dyn FnMut(&[Helper]),
) -> Result<([PathBuf; 3], bool)> {
    let _ = fs::create_dir_all(dir);
    let found = find(dir);
    let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
    let mut list: Vec<Helper> = found
        .iter()
        .zip(NAMES)
        .filter(|(f, name)| **f == Found::Missing && wanted.contains(name))
        .map(|(_, name)| Helper {
            name: name.to_string(),
            done: 0,
            total: None,
            finished: false,
        })
        .collect();
    if !list.is_empty() {
        progress(&list);
    }
    let own = matches!(found[0], Found::Own(_) | Found::Missing);
    let mut paths: [PathBuf; 3] = Default::default();
    for (i, (name, have)) in NAMES.into_iter().zip(found).enumerate() {
        if let Some(p) = have.path() {
            paths[i] = p.to_path_buf();
            continue;
        }
        if !wanted.contains(&name) {
            continue;
        }
        let r = match (&have, asset(name, os, arch)) {
            (Found::Broken(_), _) => Err(cannot_use(name, true)),
            (_, None) => Err(cannot_use(name, false)),
            (_, Some(asset)) => {
                let dest = own_copy(dir, name);
                let at = list.iter().position(|h| h.name == name).unwrap_or(0);
                install(&asset, &dest, &mut |done, total| {
                    list[at].done = done;
                    list[at].total = total;
                    progress(&list);
                })
                .and_then(|()| {
                    list[at].finished = true;
                    progress(&list);
                    if version(&dest, name).is_some() {
                        Ok(dest)
                    } else {
                        // Leave nothing that looks finished.
                        let _ = fs::remove_file(&dest);
                        Err(cannot_use(name, true))
                    }
                })
            }
        };
        match r {
            Ok(p) => paths[i] = p,
            // yt-dlp still works for many videos without deno.
            Err(_) if name == "deno" => {}
            Err(e) => return Err(e.context(format!("could not get {name}"))),
        }
    }
    Ok((paths, own))
}

fn find_on_path(name: &str, path: Option<&OsStr>) -> Option<PathBuf> {
    std::env::split_paths(path?)
        .map(|dir| {
            dir.join(name)
                .with_extension(std::env::consts::EXE_EXTENSION)
        })
        .find(|file| file.is_file())
}

/// Download, check and unpack one tool. It only appears at `dest` once
/// complete. `progress` gets the bytes so far and the size, when known.
fn install(asset: &Asset, dest: &Path, progress: &mut dyn FnMut(u64, Option<u64>)) -> Result<()> {
    let temp = dest.with_extension("download");
    let _ = fs::remove_dir_all(&temp);
    fs::create_dir_all(&temp)?;
    let _cleanup = Scratch(temp.clone());

    let file_name = asset.url.rsplit('/').next().unwrap_or_default();
    let inside = asset.inside.as_deref();
    let archive = temp.join(file_name);

    // Without a read timeout a stalled connection would wait forever, holding up every download.
    let agent = ureq::AgentBuilder::new()
        .timeout_read(Duration::from_secs(30))
        .build();

    // Download archive file
    {
        let resp = agent
            .get(&asset.url)
            .call()
            .with_context(|| format!("could not download {file_name}"))?;
        let total = resp
            .header("Content-Length")
            .and_then(|l| l.parse::<u64>().ok());
        let mut reader = resp.into_reader();
        let mut writer = BufWriter::new(File::create(&archive)?);
        let mut chunk = vec![0; 1 << 16];
        let (mut done, mut shown) = (0u64, 0u64);
        progress(0, total);
        loop {
            let n = reader
                .read(&mut chunk)
                .with_context(|| format!("the download of {file_name} broke off"))?;
            if n == 0 {
                break;
            }
            writer.write_all(&chunk[..n])?;
            done += n as u64;
            // About a hundred updates for a large file, at most one per 256 KB.
            if done - shown >= (total.unwrap_or(0) / 100).max(1 << 18) {
                shown = done;
                progress(done, total);
            }
        }
        writer.flush()?;
        progress(done, total.or(Some(done)));
    }

    // Download checksum file
    let sums = {
        let resp = agent
            .get(&asset.sums)
            .call()
            .with_context(|| format!("could not download the checksums for {file_name}"))?;
        resp.into_string()
            .with_context(|| format!("failed reading checksums for {file_name}"))?
    };

    let expected = expected_hash(&sums, file_name)
        .with_context(|| format!("no published checksum for {file_name}"))?;
    let actual = sha256(&archive)?;
    if !actual.eq_ignore_ascii_case(expected) {
        bail!("{file_name} does not match its published checksum");
    }

    let program = match inside {
        Some(inside) => {
            let extracted = temp.join("extracted_bin");
            if file_name.ends_with(".tar.xz") {
                let tar_path = temp.join("archive.tar");
                {
                    let mut src = BufReader::new(File::open(&archive)?);
                    let mut dst = BufWriter::new(File::create(&tar_path)?);
                    lzma_rs::xz_decompress(&mut src, &mut dst)
                        .with_context(|| format!("could not decompress xz {file_name}"))?;
                }
                let mut tar_archive = tar::Archive::new(File::open(&tar_path)?);
                let mut found = false;
                for entry in tar_archive.entries()? {
                    let mut entry = entry?;
                    if entry.path()? == Path::new(inside) {
                        entry.unpack(&extracted)?;
                        found = true;
                        break;
                    }
                }
                ensure!(found, "could not find {inside} inside {file_name}");
            } else if file_name.ends_with(".zip") {
                let mut zip_archive = zip::ZipArchive::new(File::open(&archive)?)
                    .with_context(|| format!("could not open zip {file_name}"))?;
                let mut zip_file = zip_archive
                    .by_name(inside)
                    .with_context(|| format!("could not find {inside} inside {file_name}"))?;
                let mut dest_file = File::create(&extracted)?;
                io::copy(&mut zip_file, &mut dest_file)?;
            } else {
                bail!("unsupported archive format for {file_name}");
            }
            extracted
        }
        None => archive,
    };

    ensure!(program.is_file(), "{file_name} did not contain the program");
    make_executable(&program)?;
    // `rename` won't overwrite on Windows, so remove any stale copy first.
    let _ = fs::remove_file(dest);
    fs::rename(&program, dest)?;
    Ok(())
}

/// A download folder, removed however `install` ends: an ffmpeg archive and
/// its unpacked tar take some 300 MB.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[cfg(unix)]
pub fn make_executable(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
    Ok(())
}

#[cfg(not(unix))]
pub fn make_executable(_path: &Path) -> Result<()> {
    Ok(())
}

pub fn sha256(path: &Path) -> Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut chunk = vec![0; 1 << 20];
    loop {
        let n = file.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        hasher.update(&chunk[..n]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// The hash for `file_name` in a checksum file. Most list `HASH  NAME` lines. Deno's
/// Windows one is PowerShell output for a single file, whose path was the build machine's.
pub fn expected_hash<'a>(sums: &'a str, file_name: &str) -> Option<&'a str> {
    let is_hash = |word: &&str| word.len() == 64 && word.bytes().all(|b| b.is_ascii_hexdigit());
    let listed = sums
        .lines()
        .find(|line| line.split_whitespace().last() == Some(file_name))
        .and_then(|line| line.split_whitespace().find(is_hash));
    listed.or_else(|| {
        let mut hashes = sums.split_whitespace().filter(is_hash);
        hashes.next().filter(|_| hashes.next().is_none())
    })
}

const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// Let ytcut's own yt-dlp replace itself with the latest release: at most
/// once a day, or now with `force`, after a failure that looks like an old
/// version. A copy on PATH is never touched. Returns whether it ran and
/// succeeded.
pub fn update_yt_dlp(tools: &Tools, force: bool) -> bool {
    if !tools.own_yt_dlp {
        return false;
    }
    let stamp = tools.yt_dlp.with_file_name("yt-dlp.updated");
    let recent = fs::metadata(&stamp)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .is_some_and(|age| age < DAY);
    if recent && !force {
        return false;
    }
    let ok = Command::new(&tools.yt_dlp)
        .arg("-U")
        .stdin(Stdio::null())
        .output()
        .is_ok_and(|o| o.status.success());
    let _ = fs::write(&stamp, "");
    ok
}

/// Write a script that a test then runs. Another process writes it: a write
/// handle of our own could be inherited by a parallel test's fork, and running
/// the script would then fail with "text file busy".
#[cfg(all(test, unix))]
pub fn write_script(path: &Path, text: &str) {
    let done = Command::new("sh")
        .args(["-c", r#"printf %s "$2" > "$1" && chmod +x "$1""#, "sh"])
        .arg(path)
        .arg(text)
        .status()
        .unwrap();
    assert!(done.success());
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH: &str = "767ba9dce7052aa196f8b12652f433d76de128ba168966fa84b6394d5e6c6795";
    const OTHER: &str = "f5389d3698ecde4ef06f4e6b1ce0294fe9ac1396228c8990b8d3416d6d177a7d";

    #[test]
    fn expected_hash_finds_the_exact_name_in_a_list() {
        let sums = format!("{OTHER}  yt-dlp_linux.zip\n{HASH}  yt-dlp_linux\n");
        assert_eq!(expected_hash(&sums, "yt-dlp_linux"), Some(HASH));
        assert_eq!(expected_hash(&sums, "missing"), None);
    }

    #[test]
    fn expected_hash_reads_powershell_output_for_one_file() {
        let sums = format!(
            "\r\nAlgorithm : SHA256\r\nHash      : {HASH}\r\nPath      : C:\\a\\deno.zip\r\n"
        );
        assert_eq!(expected_hash(&sums, "deno.zip"), Some(HASH));
    }

    #[test]
    fn a_failed_install_leaves_nothing() {
        let dir = std::env::temp_dir().join(format!("ytcut-install-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("ffmpeg");
        let asset = Asset {
            url: "http://127.0.0.1:1/ffmpeg.zip".into(),
            sums: "http://127.0.0.1:1/sums".into(),
            inside: Some("ffmpeg".into()),
        };
        assert!(install(&asset, &dest, &mut |_, _| {}).is_err());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn sha256_hashes_a_file() {
        let path = std::env::temp_dir().join(format!("ytcut-test-{}", std::process::id()));
        fs::write(&path, "hello").unwrap();
        let hash = sha256(&path).unwrap();
        let _ = fs::remove_file(&path);
        assert_eq!(
            hash,
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
        );
    }

    #[test]
    fn every_supported_system_has_downloads_or_a_hint() {
        for (os, arch) in [
            ("linux", "x86_64"),
            ("linux", "aarch64"),
            ("windows", "x86_64"),
            ("windows", "aarch64"),
        ] {
            for name in NAMES {
                assert!(asset(name, os, arch).is_some(), "{name} {os} {arch}");
            }
        }
        let ff = asset("ffmpeg", "linux", "aarch64").unwrap();
        assert!(ff
            .url
            .ends_with("ffmpeg-master-latest-linuxarm64-gpl.tar.xz"));
        assert_eq!(
            ff.inside.as_deref(),
            Some("ffmpeg-master-latest-linuxarm64-gpl/bin/ffmpeg")
        );
        // ffmpeg's makers publish no macOS build; the person is told what to install.
        assert!(asset("yt-dlp", "macos", "aarch64").is_some());
        assert!(asset("deno", "macos", "aarch64").is_some());
        assert_eq!(asset("ffmpeg", "macos", "aarch64"), None);
        assert_eq!(asset("yt-dlp", "freebsd", "x86_64"), None);
        assert!(install_hint("ffmpeg", System::Mac).contains("brew install ffmpeg"));
        assert!(install_hint("yt-dlp", System::NixOs).contains("nixpkgs#yt-dlp"));
        assert!(install_hint("ffmpeg", System::Windows).contains("winget install Gyan.FFmpeg"));
    }

    #[cfg(unix)]
    mod choosing {
        use super::*;

        /// A folder with a fake PATH folder and ytcut's own tools folder.
        fn setup(name: &str) -> (PathBuf, PathBuf, PathBuf) {
            let root =
                std::env::temp_dir().join(format!("ytcut-tools-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            let (bin, own) = (root.join("bin"), root.join("own"));
            fs::create_dir_all(&bin).unwrap();
            fs::create_dir_all(&own).unwrap();
            (root, bin, own)
        }

        fn program(path: &Path, output: &str, works: bool) {
            let code = if works { 0 } else { 1 };
            write_script(path, &format!("#!/bin/sh\necho '{output}'\nexit {code}\n"));
        }

        #[test]
        fn path_comes_first_then_ytcuts_own_copy() {
            let (root, bin, own) = setup("order");
            program(&bin.join("yt-dlp"), "2025.12.08", true);
            program(&own.join("yt-dlp"), "2024.01.01", true);
            program(&own.join("ffmpeg"), "ffmpeg version 7.1 Copyright", true);
            let found = find_in(&own, Some(bin.as_os_str()));
            assert_eq!(found[0], Found::Path(bin.join("yt-dlp")));
            assert_eq!(found[1], Found::Own(own.join("ffmpeg")));
            assert_eq!(found[2], Found::Missing);
            assert_eq!(
                version(&own.join("ffmpeg"), "ffmpeg").as_deref(),
                Some("7.1")
            );
            fs::remove_dir_all(root).unwrap();
        }

        #[test]
        fn a_broken_copy_is_passed_over() {
            let (root, bin, own) = setup("broken");
            program(&bin.join("yt-dlp"), "broken", false);
            program(&own.join("yt-dlp"), "2025.12.08", true);
            program(&bin.join("deno"), "deno 2.1.4 (stable)", true);
            program(&own.join("ffmpeg"), "no", false);
            let found = find_in(&own, Some(bin.as_os_str()));
            assert_eq!(found[0], Found::Own(own.join("yt-dlp")));
            assert_eq!(found[1], Found::Broken(own.join("ffmpeg")));
            assert_eq!(found[2], Found::Path(bin.join("deno")));
            fs::remove_dir_all(root).unwrap();
        }

        #[test]
        fn only_ytcuts_own_yt_dlp_is_updated_and_at_most_daily() {
            let (root, bin, own) = setup("update");
            let log = root.join("log");
            for p in [bin.join("yt-dlp"), own.join("yt-dlp")] {
                write_script(
                    &p,
                    &format!("#!/bin/sh\necho \"$0 $*\" >> '{}'\n", log.display()),
                );
            }
            let tools = |yt_dlp: PathBuf, own_yt_dlp| Tools {
                yt_dlp,
                ffmpeg: PathBuf::new(),
                deno: PathBuf::new(),
                own_yt_dlp,
            };
            let system = tools(bin.join("yt-dlp"), false);
            assert!(!update_yt_dlp(&system, true));
            assert!(!log.exists(), "the copy on PATH is never updated");
            let mine = tools(own.join("yt-dlp"), true);
            assert!(update_yt_dlp(&mine, false));
            assert!(!update_yt_dlp(&mine, false), "once a day");
            assert!(
                update_yt_dlp(&mine, true),
                "again after an outdated failure"
            );
            let runs = fs::read_to_string(&log).unwrap();
            assert_eq!(runs.lines().count(), 2);
            assert!(runs.lines().all(|l| l.ends_with("own/yt-dlp -U")));
            fs::remove_dir_all(root).unwrap();
        }
    }
}
