//! Verification and installation for published Threadlane packages.

#![cfg(unix)]

use std::collections::BTreeMap;
use std::fs::{self, File, Permissions};
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use anyhow::{Context as _, Result, bail, ensure};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use minisign_verify::{PublicKey, Signature};
use semver::Version;
use serde::Deserialize;
use sha2::{Digest as _, Sha256};

pub mod cli;

const RELEASES: &str = "https://github.com/wheregmis/threadlane/releases";
const MANIFEST: &str = "threadlane-update.json";
const CURRENT: &str = env!("CARGO_PKG_VERSION");
const PUBLIC_KEY: &str = match option_env!("THREADLANE_UPDATER_PUBLIC_KEY") {
    Some(key) => key,
    None => "",
};

/// An installed component that can be replaced by a release package.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Component {
    Desktop,
    Hub,
}

#[derive(Debug, Deserialize)]
struct Manifest {
    version: String,
    packages: BTreeMap<String, String>,
}

impl Component {
    fn target(self) -> Result<PathBuf> {
        let executable = std::env::current_exe()?;
        // The service runs as `threadlane hub run`, or as the old
        // `threadlane-hub` command (docs/one-hub-per-machine.md §7).
        let names: &[&str] = match self {
            Self::Desktop => &["threadlane-desktop"],
            Self::Hub => &["threadlane-hub", cli::CLI],
        };
        ensure!(
            executable
                .file_name()
                .is_some_and(|file| names.iter().any(|name| file == *name))
                && executable.is_file(),
            "Install the official Threadlane package to enable updates."
        );
        #[cfg(target_os = "macos")]
        if self == Self::Desktop {
            let bundle = executable
                .ancestors()
                .nth(3)
                .filter(|path| executable == path.join("Contents/MacOS/threadlane-desktop"))
                .context("Updates require the Threadlane app bundle")?;
            check_bundle(bundle)?;
            return Ok(bundle.to_owned());
        }
        Ok(executable)
    }

    /// Whether this build and its installation support checking for updates.
    pub fn available(self) -> bool {
        platform().is_ok() && !PUBLIC_KEY.trim().is_empty() && self.target().is_ok()
    }

    /// Checks the signed manifest and returns a newer version if available.
    pub fn check(self) -> Result<Option<String>> {
        self.target()?;
        let (platform, extension) = platform()?;
        let Some(manifest) = latest()? else {
            return Ok(None);
        };
        ensure!(
            manifest
                .packages
                .contains_key(&package_name(&manifest.version, platform, extension)),
            "No update package is published for this platform"
        );
        Ok(Some(manifest.version))
    }

    /// Installs the version the user selected and returns its launch path.
    pub fn install(self, expected: &str) -> Result<PathBuf> {
        let target = self.target()?;
        let (platform, extension) = platform()?;
        let manifest = latest()?
            .filter(|manifest| manifest.version == expected)
            .context("The available release changed. Check for updates again.")?;
        let name = package_name(expected, platform, extension);
        let checksum = manifest
            .packages
            .get(&name)
            .context("No package for this platform")?;
        let parent = target
            .parent()
            .context("Cannot locate the installation directory")?;
        let staging = tempfile::tempdir_in(parent)
            .context("Cannot stage the update in the installation directory")?;
        let archive = staging.path().join(&name);
        fetch_package(
            &format!("{RELEASES}/download/v{expected}/{name}"),
            checksum,
            &archive,
        )?;

        let unpacked = unpack(&archive, staging.path())?;

        #[cfg(target_os = "macos")]
        if self == Self::Desktop {
            let app = unpacked.join("Threadlane.app");
            check_bundle(&app)?;
            ensure!(
                Command::new("/usr/bin/codesign")
                    .args(["--verify", "--deep", "--strict"])
                    .arg(&app)
                    .status()?
                    .success(),
                "The updated app failed macOS signature verification"
            );
            use rustix::fs::{CWD, RenameFlags, renameat_with};
            renameat_with(CWD, &app, CWD, &target, RenameFlags::EXCHANGE)
                .context("Cannot replace the installed app")?;
            return Ok(target);
        }
        replace_executable(&unpacked, &target, self == Self::Desktop)?;
        if self == Self::Hub {
            replace_hub_sibling(&unpacked, &target)?;
        }
        Ok(target)
    }
}

/// After the service's own program is replaced, also replaces the other of
/// `threadlane` and `threadlane-hub` where both are installed side by side,
/// so the two never run different builds.
fn replace_hub_sibling(unpacked: &Path, target: &Path) -> Result<()> {
    let Some(name) = target.file_name() else {
        return Ok(());
    };
    let other = if name == cli::CLI {
        "threadlane-hub"
    } else {
        cli::CLI
    };
    let sibling = target.with_file_name(other);
    if !sibling.is_file() || !unpacked.join(other).is_file() {
        return Ok(());
    }
    replace_executable(unpacked, &sibling, false)
        .with_context(|| format!("Cannot update {}", sibling.display()))
}

/// Stages the executable before replacing any installed file.
fn replace_executable(unpacked: &Path, target: &Path, with_cli: bool) -> Result<()> {
    replace_executable_with(unpacked, target, with_cli, &|binary, target| {
        fs::rename(binary, target).context("Cannot replace the installed executable")
    })
}

fn replace_executable_with(
    unpacked: &Path,
    target: &Path,
    with_cli: bool,
    commit: &dyn Fn(&Path, &Path) -> Result<()>,
) -> Result<()> {
    let binary = unpacked.join(target.file_name().context("Missing executable name")?);
    let metadata = fs::symlink_metadata(&binary)?;
    ensure!(
        metadata.is_file() && metadata.len() > 0,
        "The release executable is missing"
    );
    fs::set_permissions(
        &binary,
        Permissions::from_mode(fs::metadata(target)?.permissions().mode() & 0o777),
    )?;
    File::open(&binary)?.sync_all()?;
    if with_cli {
        let source = unpacked.join(cli::CLI);
        cli::packaged(&source)?;
        cli::sync_pair(
            &source,
            &target.with_file_name(cli::CLI),
            cli::DesktopUpdate {
                staged: &binary,
                target,
                commit: &|| commit(&binary, target),
            },
        )
        .context("Cannot update the desktop and its managed CLI")
    } else {
        commit(&binary, target)
    }
}

#[cfg(target_os = "macos")]
fn check_bundle(bundle: &Path) -> Result<()> {
    ensure!(
        bundle.extension().is_some_and(|ext| ext == "app"),
        "Updates require the Threadlane app bundle"
    );
    let output = Command::new("/usr/bin/plutil")
        .args(["-extract", "CFBundleIdentifier", "raw", "-o", "-"])
        .arg(bundle.join("Contents/Info.plist"))
        .output()?;
    ensure!(
        output.status.success()
            && String::from_utf8_lossy(&output.stdout).trim() == "dev.threadlane.desktop",
        "Updates require the official Threadlane app bundle"
    );
    Ok(())
}

fn platform() -> Result<(&'static str, &'static str)> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => Ok(("macos-arm64", "zip")),
        ("linux", "x86_64") => Ok(("linux-x86_64", "tar.gz")),
        ("linux", "aarch64") => Ok(("linux-aarch64", "tar.gz")),
        _ => bail!("No update package is published for this platform"),
    }
}

fn package_name(version: &str, platform: &str, extension: &str) -> String {
    format!("Threadlane-{version}-{platform}.{extension}")
}

fn download(url: &str, timeout: Duration) -> Result<impl Read> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .timeout_global(Some(timeout))
        .build()
        .into();
    let response = agent.get(url).call().map_err(|error| match error {
        ureq::Error::StatusCode(404) => anyhow::Error::new(NoRelease("It is not published")),
        other => anyhow::Error::new(other).context("Cannot reach Threadlane releases"),
    })?;
    Ok(response.into_body().into_reader())
}

/// A release, or its package for this platform, that is not published.
#[derive(Debug)]
struct NoRelease(&'static str);

impl std::fmt::Display for NoRelease {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for NoRelease {}

fn latest() -> Result<Option<Manifest>> {
    let manifest = signed_manifest(&format!("{RELEASES}/latest/download/{MANIFEST}"))?;
    newer(manifest, CURRENT)
}

/// The signed manifest at `url`, checked against this build's key.
fn signed_manifest(url: &str) -> Result<Manifest> {
    ensure!(
        !PUBLIC_KEY.trim().is_empty(),
        "Updates require a signed release build"
    );
    let mut manifest = Vec::new();
    download(url, Duration::from_secs(12))?
        .take(64 * 1024)
        .read_to_end(&mut manifest)?;
    let mut signature = String::new();
    download(&format!("{url}.sig"), Duration::from_secs(12))?
        .take(4096)
        .read_to_string(&mut signature)?;
    verified_manifest(&manifest, &signature, PUBLIC_KEY)
}

/// On Linux, brings the recorded CLI beside this desktop to this build,
/// from this build's own release package, checked against its release's
/// signed manifest as an update's is. An update from an app whose updater
/// replaced only the desktop leaves the CLI behind; this catches it up at
/// the next start, and a start whose download failed tries again at the
/// next. Gives the CLI's path and what was found or done, or `None` when
/// there is nothing to say: not a Linux release install, or a CLI that is
/// not ours or already on this build or newer. Only a CLI an installer
/// recorded is replaced, never with an older build, and it is never run.
pub fn match_cli_beside_desktop() -> Result<Option<(PathBuf, cli::Sync)>> {
    if cfg!(target_os = "macos") || PUBLIC_KEY.trim().is_empty() || platform().is_err() {
        return Ok(None);
    }
    let Ok(desktop) = Component::Desktop.target() else {
        return Ok(None);
    };
    cli::recover_pair(&desktop)?;
    let target = desktop.with_file_name(cli::CLI);
    let current = Version::parse(CURRENT)?;
    Ok(reconcile_cli(&target, &current, &release_package)?.map(|synced| (target, synced)))
}

/// Fetches this platform's package of release `version` into `staging` and
/// unpacks it there, giving the unpacked folder.
type Fetch<'a> = &'a dyn Fn(&Version, &Path) -> Result<PathBuf>;

/// [match_cli_beside_desktop] for the CLI at `target` and build `current`,
/// with packages from `fetch`. Nothing is fetched unless the record says
/// the CLI is ours and older than `current`.
fn reconcile_cli(target: &Path, current: &Version, fetch: Fetch) -> Result<Option<cli::Sync>> {
    if !cli::may_update(target, current)? {
        return Ok(cli::earlier_install(target)?.map(|_| cli::Sync::EarlierInstall));
    }
    let staging = tempfile::tempdir().context("Cannot stage the release package")?;
    let unpacked = fetch(current, staging.path())?;
    let source = unpacked.join(cli::CLI);
    cli::packaged(&source)?;
    cli::sync(&source, target).map(Some)
}

/// Brings the CLI beside this Linux desktop that an installer from before
/// the record wrote (`earlier`, [cli::Sync::EarlierInstall]) to this build,
/// from this build's own signed release package, once the user asked for
/// it. It is never run, and replaced only while it is still that file and
/// is the CLI an earlier signed release published: see [cli::repair].
/// Gives what was done.
pub fn repair_cli_beside_desktop(earlier: &cli::Earlier) -> Result<cli::Sync> {
    ensure!(
        !cfg!(target_os = "macos") && !PUBLIC_KEY.trim().is_empty(),
        "Install the official Threadlane package to enable updates."
    );
    platform()?;
    let target = Component::Desktop.target()?.with_file_name(cli::CLI);
    ensure!(
        earlier.path() == target,
        "{} is not the threadlane CLI beside this app",
        earlier.path().display()
    );
    let current = Version::parse(CURRENT)?;
    repair_cli(earlier, &current, &release_package)
}

/// Brings the CLI an older installer left (`earlier`) to the build of the
/// CLI in this app's macOS bundle, `bundled`, version `current`, once the
/// user asked for it: see [cli::repair]. Each release it is checked
/// against comes from Threadlane releases, as an update's does.
pub fn repair_cli_from(
    bundled: &Path,
    earlier: &cli::Earlier,
    current: &Version,
) -> Result<cli::Sync> {
    cli::repair(bundled, earlier, current, &|version| {
        published_cli(&release_package, version)
    })
}

/// [repair_cli_beside_desktop] for build `current`, with packages from
/// `fetch`. Nothing is fetched for a CLI that is not an older installer's.
fn repair_cli(earlier: &cli::Earlier, current: &Version, fetch: Fetch) -> Result<cli::Sync> {
    // A repair that adopted the CLI and then failed to replace it left it
    // recorded: asked again, it is synced as at a start. Any other file
    // there is not fetched for.
    let path = earlier.path();
    if cli::earlier_install(path)?.as_ref() != Some(earlier) && !cli::may_update(path, current)? {
        return Ok(cli::Sync::NotOurs(cli::CHANGED_SINCE_ASKED));
    }
    let staging = tempfile::tempdir().context("Cannot stage the release package")?;
    let unpacked = fetch(current, staging.path())?;
    let source = unpacked.join(cli::CLI);
    cli::packaged(&source)?;
    cli::repair(&source, earlier, current, &|version| {
        published_cli(fetch, version)
    })
}

/// The SHA-256 of the CLI in this platform's package of release `version`
/// from `fetch`, or `None` when that release, its package or its CLI is
/// not published.
fn published_cli(fetch: Fetch, version: &Version) -> Result<Option<String>> {
    let staging = tempfile::tempdir().context("Cannot stage the release package")?;
    let unpacked = match fetch(version, staging.path()) {
        Ok(unpacked) => unpacked,
        Err(error) if error.downcast_ref::<NoRelease>().is_some() => return Ok(None),
        Err(error) => return Err(error),
    };
    cli::published_digest(&unpacked.join(cli::CLI))
}

/// [Fetch] from Threadlane releases: the package is checked against
/// release `version`'s signed manifest.
fn release_package(version: &Version, staging: &Path) -> Result<PathBuf> {
    let (platform, extension) = platform()?;
    let manifest = signed_manifest(&format!("{RELEASES}/download/v{version}/{MANIFEST}"))?;
    ensure!(
        Version::parse(&manifest.version)? == *version,
        "The release manifest is for another version"
    );
    let name = package_name(&manifest.version, platform, extension);
    let checksum = manifest
        .packages
        .get(&name)
        .ok_or(NoRelease("No package for this platform"))?;
    let archive = staging.join(&name);
    fetch_package(
        &format!("{RELEASES}/download/v{version}/{name}"),
        checksum,
        &archive,
    )?;
    unpack(&archive, staging)
}

/// Unpacks `archive` into a new `unpacked` folder in `staging`.
fn unpack(archive: &Path, staging: &Path) -> Result<PathBuf> {
    let unpacked = staging.join("unpacked");
    fs::create_dir(&unpacked)?;
    let status = Command::new("/usr/bin/tar")
        .arg("-xf")
        .arg(archive)
        .arg("-C")
        .arg(&unpacked)
        .status()
        .context("Cannot unpack the release package")?;
    ensure!(status.success(), "Cannot unpack the release package");
    Ok(unpacked)
}

fn verified_manifest(bytes: &[u8], signature: &str, key: &str) -> Result<Manifest> {
    let key = PublicKey::decode(&String::from_utf8(STANDARD.decode(key.trim())?)?)?;
    let signature = Signature::decode(&String::from_utf8(STANDARD.decode(signature.trim())?)?)?;
    key.verify(bytes, &signature, false)
        .context("The release manifest signature is invalid")?;
    let manifest: Manifest = serde_json::from_slice(bytes)?;
    let version = Version::parse(&manifest.version)?;
    ensure!(
        version.pre.is_empty() && version.build.is_empty(),
        "Expected a stable release version"
    );
    Ok(manifest)
}

fn newer(manifest: Manifest, current: &str) -> Result<Option<Manifest>> {
    Ok((Version::parse(&manifest.version)? > Version::parse(current)?).then_some(manifest))
}

#[cfg(test)]
fn verified_update(
    bytes: &[u8],
    signature: &str,
    key: &str,
    current: &str,
) -> Result<Option<Manifest>> {
    newer(verified_manifest(bytes, signature, key)?, current)
}

fn fetch_package(url: &str, checksum: &str, archive: &Path) -> Result<()> {
    const MAX_BYTES: u64 = 512 * 1024 * 1024;
    let mut response = download(url, Duration::from_secs(300))?.take(MAX_BYTES + 1);
    let mut file = File::create(archive)?;
    let mut hash = Sha256::new();
    let mut buffer = [0; 32 * 1024];
    loop {
        let size = response.read(&mut buffer)?;
        if size == 0 {
            break;
        }
        hash.update(&buffer[..size]);
        file.write_all(&buffer[..size])?;
    }
    ensure!(
        response.limit() > 0,
        "The release package exceeds the download limit"
    );
    ensure!(
        hex::encode(hash.finalize()) == checksum,
        "The release package checksum is invalid"
    );
    Ok(())
}

/// Starts the updated app with the same arguments.
pub fn relaunch_desktop(path: &Path) -> Result<()> {
    let args = std::env::args_os().skip(1);
    if cfg!(target_os = "macos") {
        let status = Command::new("/usr/bin/open")
            .arg("-n")
            .arg(path)
            .arg("--args")
            .args(args)
            .status()?;
        ensure!(
            status.success(),
            "The update was installed. Open Threadlane to finish restarting."
        );
    } else {
        Command::new(path)
            .args(args)
            .spawn()
            .context("The update was installed. Open Threadlane to finish restarting.")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Generated with Cargo Packager's signer and a disposable test key.
    const KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IENDRjk2MzQyOEQzQzI5NDgKUldSSUtUeU5RbVA1ekhMWUVqd3lYQjFJV2VSOWxOQXhsZExCczdLN1BSYUpHeWd6RnVZb1dSZmQK";
    const SIGNATURE: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIGNhcmdvLXBhY2thZ2VyIHNlY3JldCBrZXkKUlVSSUtUeU5RbVA1ekg3RWJ0b1BpTmJ2dzI3UURXMmdidVgxZnE5R08wanpKY2M5UXQ5cW9YY0hGbzhYTDRoWGlXZ0ErQlNabHVRLzZkUWJmc3dNNEt0ZWY0Z0gyRkpIZVEwPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk1MDk5ODgwCWZpbGU6bWFuaWZlc3QuanNvbgpzcUhNbTIraGhEeHRaZkdXMFVWSlJ2VDQyVW1JaU0rTGpEbEprMTFQT1ozQnRZUGd2THFtNElJSDczbXUxdXFqaUMyRHBZWElWM1BiRm5URE5aUVhCdz09Cg==";
    const MANIFEST: &[u8] =
        b"{\"version\":\"1.2.3\",\"packages\":{\"Threadlane-1.2.3-macos-arm64.zip\":\"example\"}}\n";

    #[test]
    fn offers_only_newer_authentic_releases() {
        let update = verified_update(MANIFEST, SIGNATURE, KEY, "1.2.2")
            .unwrap()
            .unwrap();
        assert_eq!(update.version, "1.2.3");
        assert!(
            update
                .packages
                .contains_key(&package_name(&update.version, "macos-arm64", "zip"))
        );
        for current in ["1.2.3", "1.2.4"] {
            assert!(
                verified_update(MANIFEST, SIGNATURE, KEY, current)
                    .unwrap()
                    .is_none()
            );
        }
        let changed = String::from_utf8_lossy(MANIFEST).replace("example", "tampered");
        assert!(verified_update(changed.as_bytes(), SIGNATURE, KEY, "1.2.2").is_err());
    }

    mod linux_install {
        use super::super::*;
        use threadlane_testkit::script::write_executable;

        fn cli(path: &Path, version: &str) {
            write_executable(
                path,
                &format!("#!/bin/sh\n[ \"$1\" = --version ] && echo 'threadlane {version}'\n"),
            );
        }

        /// An install folder as `install.sh` leaves it: the desktop and a
        /// recorded CLI on `version`.
        fn installed(dir: &Path, version: &str) {
            fs::create_dir_all(dir).unwrap();
            fs::write(dir.join("threadlane-desktop"), format!("desktop {version}")).unwrap();
            let target = dir.join(cli::CLI);
            cli(&target, version);
            fs::write(dir.join(cli::RECORD), cli::record_line(&target, version)).unwrap();
        }

        /// An unpacked release package on `version`.
        fn package(dir: &Path, version: &str) {
            fs::create_dir_all(dir).unwrap();
            fs::write(dir.join("threadlane-desktop"), format!("desktop {version}")).unwrap();
            cli(&dir.join(cli::CLI), version);
        }

        #[test]
        fn updates_the_cli_beside_the_desktop() {
            let dir = tempfile::tempdir().unwrap();
            let bin = dir.path().join("bin");
            installed(&bin, "0.1.57");
            let unpacked = dir.path().join("unpacked");
            package(&unpacked, "0.1.58");
            let packaged = fs::read(unpacked.join(cli::CLI)).unwrap();
            replace_executable(&unpacked, &bin.join("threadlane-desktop"), true).unwrap();
            assert_eq!(
                fs::read_to_string(bin.join("threadlane-desktop")).unwrap(),
                "desktop 0.1.58"
            );
            assert_eq!(fs::read(bin.join(cli::CLI)).unwrap(), packaged);
        }

        #[test]
        fn desktop_replace_failure_rolls_back_the_already_swapped_cli() {
            let dir = tempfile::tempdir().unwrap();
            let bin = dir.path().join("bin");
            installed(&bin, "0.1.57");
            let target = bin.join("threadlane-desktop");
            let cli_target = bin.join(cli::CLI);
            let before = fs::read(&cli_target).unwrap();
            let identity = cli::record_line(&cli_target, "0.1.57");
            let unpacked = dir.path().join("unpacked");
            package(&unpacked, "0.1.58");
            let new_cli = fs::read(unpacked.join(cli::CLI)).unwrap();
            let result = replace_executable_with(&unpacked, &target, true, &|_, _| {
                assert_eq!(fs::read(&cli_target).unwrap(), new_cli);
                bail!("injected desktop rename failure")
            });
            assert!(
                result
                    .unwrap_err()
                    .to_string()
                    .contains("Cannot update the desktop")
            );
            assert_eq!(fs::read_to_string(&target).unwrap(), "desktop 0.1.57");
            assert_eq!(fs::read(&cli_target).unwrap(), before);
            assert_eq!(cli::record_line(&cli_target, "0.1.57"), identity);
            replace_executable(&unpacked, &target, true).unwrap();
            assert_eq!(fs::read_to_string(&target).unwrap(), "desktop 0.1.58");
            assert_eq!(fs::read(&cli_target).unwrap(), new_cli);
        }

        #[test]
        fn recovery_after_an_interrupted_pair_keeps_only_a_matched_install() {
            for desktop_renamed in [false, true] {
                let dir = tempfile::tempdir().unwrap();
                let bin = dir.path().join("bin");
                installed(&bin, "0.1.57");
                let target = bin.join("threadlane-desktop");
                let cli_target = bin.join(cli::CLI);
                let old_cli = fs::read(&cli_target).unwrap();
                let unpacked = dir.path().join("unpacked");
                package(&unpacked, "0.1.58");
                let new_cli = fs::read(unpacked.join(cli::CLI)).unwrap();
                let interrupted = std::panic::catch_unwind(|| {
                    let _ = replace_executable_with(&unpacked, &target, true, &|staged, target| {
                        assert_eq!(fs::read(&cli_target).unwrap(), new_cli);
                        if desktop_renamed {
                            fs::rename(staged, target).unwrap();
                        }
                        panic!("interrupted between the update and cleanup");
                    });
                });
                assert!(interrupted.is_err());

                cli::recover_pair(&target).unwrap();
                cli::recover_pair(&target).unwrap(); // No remaining transaction.
                if desktop_renamed {
                    assert_eq!(fs::read(&cli_target).unwrap(), new_cli);
                    assert_eq!(fs::read_to_string(&target).unwrap(), "desktop 0.1.58");
                } else {
                    assert_eq!(fs::read(&cli_target).unwrap(), old_cli);
                    assert_eq!(fs::read_to_string(&target).unwrap(), "desktop 0.1.57");
                }
            }
        }

        #[test]
        fn recovery_does_not_replace_an_externally_managed_cli() {
            let dir = tempfile::tempdir().unwrap();
            let bin = dir.path().join("bin");
            installed(&bin, "0.1.57");
            let target = bin.join("threadlane-desktop");
            let cli_target = bin.join(cli::CLI);
            let unpacked = dir.path().join("unpacked");
            package(&unpacked, "0.1.58");
            let interrupted = std::panic::catch_unwind(|| {
                let _ = replace_executable_with(&unpacked, &target, true, &|_, _| {
                    let external = bin.join("external-cli");
                    cli(&external, "0.1.58"); // Same bytes as the signed package's CLI.
                    fs::rename(external, &cli_target).unwrap();
                    panic!("interrupted after another installer replaced the CLI");
                });
            });
            assert!(interrupted.is_err());
            let identity = cli::record_line(&cli_target, "0.1.58");
            cli::recover_pair(&target).unwrap();
            assert_eq!(cli::record_line(&cli_target, "0.1.58"), identity);
            assert_eq!(fs::read_to_string(&target).unwrap(), "desktop 0.1.57");
        }

        #[test]
        fn a_failed_cli_update_keeps_the_desktop_on_its_old_build() {
            let dir = tempfile::tempdir().unwrap();
            let bin = dir.path().join("bin");
            installed(&bin, "0.1.57");
            let before = fs::read(bin.join(cli::CLI)).unwrap();
            let unpacked = dir.path().join("unpacked");
            package(&unpacked, "0.1.58");
            // The package's CLI cannot say its version, so the sync fails.
            write_executable(&unpacked.join(cli::CLI), "#!/bin/sh\nexit 1\n");
            let target = bin.join("threadlane-desktop");
            assert!(replace_executable(&unpacked, &target, true).is_err());
            assert_eq!(fs::read_to_string(&target).unwrap(), "desktop 0.1.57");
            assert_eq!(fs::read(bin.join(cli::CLI)).unwrap(), before);

            // A package without a CLI is refused the same way.
            fs::remove_file(unpacked.join(cli::CLI)).unwrap();
            assert!(replace_executable(&unpacked, &target, true).is_err());
            assert_eq!(fs::read_to_string(&target).unwrap(), "desktop 0.1.57");

            // Once the CLI can be updated, the same release applies.
            package(&unpacked, "0.1.58");
            replace_executable(&unpacked, &target, true).unwrap();
            assert_eq!(fs::read_to_string(&target).unwrap(), "desktop 0.1.58");
        }

        #[test]
        fn an_unreadable_cli_record_keeps_the_desktop_on_its_old_build() {
            let dir = tempfile::tempdir().unwrap();
            let bin = dir.path().join("bin");
            installed(&bin, "0.1.57");
            let before = fs::read(bin.join(cli::CLI)).unwrap();
            // The record is there but cannot be read.
            fs::remove_file(bin.join(cli::RECORD)).unwrap();
            fs::create_dir(bin.join(cli::RECORD)).unwrap();
            let unpacked = dir.path().join("unpacked");
            package(&unpacked, "0.1.58");
            let target = bin.join("threadlane-desktop");
            assert!(replace_executable(&unpacked, &target, true).is_err());
            assert_eq!(fs::read_to_string(&target).unwrap(), "desktop 0.1.57");
            assert_eq!(fs::read(bin.join(cli::CLI)).unwrap(), before);

            // A folder with no record at all is not ours: the desktop updates
            // and the CLI is left alone.
            fs::remove_dir(bin.join(cli::RECORD)).unwrap();
            replace_executable(&unpacked, &target, true).unwrap();
            assert_eq!(fs::read_to_string(&target).unwrap(), "desktop 0.1.58");
            assert_eq!(fs::read(bin.join(cli::CLI)).unwrap(), before);
        }

        #[test]
        fn updates_only_the_cli_of_its_own_install_folder() {
            let dir = tempfile::tempdir().unwrap();
            // One install in a custom THREADLANE_BIN_DIR, one in the default.
            let custom = dir.path().join("opt/bin");
            let default = dir.path().join(".local/bin");
            installed(&custom, "0.1.57");
            installed(&default, "0.1.57");
            let other = fs::read(default.join(cli::CLI)).unwrap();
            let other_record = fs::read(default.join(cli::RECORD)).unwrap();
            let unpacked = dir.path().join("unpacked");
            package(&unpacked, "0.1.58");
            let packaged = fs::read(unpacked.join(cli::CLI)).unwrap();
            replace_executable(&unpacked, &custom.join("threadlane-desktop"), true).unwrap();
            assert_eq!(fs::read(custom.join(cli::CLI)).unwrap(), packaged);
            assert_eq!(fs::read(default.join(cli::CLI)).unwrap(), other);
            assert_eq!(fs::read(default.join(cli::RECORD)).unwrap(), other_record);
        }

        #[test]
        fn a_hub_update_leaves_the_cli_alone() {
            let dir = tempfile::tempdir().unwrap();
            let bin = dir.path().join("bin");
            installed(&bin, "0.1.57");
            fs::write(bin.join("threadlane-hub"), "hub 0.1.57").unwrap();
            let before = fs::read(bin.join(cli::CLI)).unwrap();
            let unpacked = dir.path().join("unpacked");
            package(&unpacked, "0.1.58");
            fs::write(unpacked.join("threadlane-hub"), "hub 0.1.58").unwrap();
            replace_executable(&unpacked, &bin.join("threadlane-hub"), false).unwrap();
            assert_eq!(fs::read(bin.join(cli::CLI)).unwrap(), before);
        }

        #[test]
        fn a_service_update_brings_the_old_hub_command_along() {
            let dir = tempfile::tempdir().unwrap();
            let bin = dir.path().join("bin");
            fs::create_dir_all(&bin).unwrap();
            for (name, text) in [(cli::CLI, "cli 0.1.57"), ("threadlane-hub", "hub 0.1.57")] {
                fs::write(bin.join(name), text).unwrap();
                fs::set_permissions(bin.join(name), Permissions::from_mode(0o755)).unwrap();
            }
            let unpacked = dir.path().join("unpacked");
            fs::create_dir_all(&unpacked).unwrap();
            fs::write(unpacked.join(cli::CLI), "cli 0.1.58").unwrap();
            fs::write(unpacked.join("threadlane-hub"), "hub 0.1.58").unwrap();
            let target = bin.join(cli::CLI);
            replace_executable(&unpacked, &target, false).unwrap();
            replace_hub_sibling(&unpacked, &target).unwrap();
            assert_eq!(fs::read_to_string(&target).unwrap(), "cli 0.1.58");
            assert_eq!(
                fs::read_to_string(bin.join("threadlane-hub")).unwrap(),
                "hub 0.1.58"
            );
        }

        /// An install folder as an installer from before the CLI record
        /// left it: the desktop, the hub and the release's CLI on `version`.
        fn installed_earlier(dir: &Path, version: &str) {
            installed(dir, version);
            fs::remove_file(dir.join(cli::RECORD)).unwrap();
            fs::write(dir.join("threadlane-hub"), format!("hub {version}")).unwrap();
        }

        /// A CLI that leaves `ran` behind whenever it is run.
        fn watched_cli(path: &Path, version: &str, ran: &Path) {
            write_executable(
                path,
                &format!(
                    "#!/bin/sh\ntouch '{}'\necho 'threadlane {version}'\n",
                    ran.display()
                ),
            );
        }

        #[test]
        fn an_update_leaves_an_unrecorded_cli_without_running_it() {
            let dir = tempfile::tempdir().unwrap();
            let bin = dir.path().join("bin");
            installed_earlier(&bin, "0.1.57");
            // Someone's own CLI beside the genuine hub of an older install.
            let ran = dir.path().join("ran");
            watched_cli(&bin.join(cli::CLI), "0.1.57", &ran);
            let before = fs::read(bin.join(cli::CLI)).unwrap();
            let unpacked = dir.path().join("unpacked");
            package(&unpacked, "0.1.58");
            let target = bin.join("threadlane-desktop");
            replace_executable(&unpacked, &target, true).unwrap();
            assert_eq!(fs::read_to_string(&target).unwrap(), "desktop 0.1.58");
            assert_eq!(fs::read(bin.join(cli::CLI)).unwrap(), before);
            assert!(!ran.exists(), "the unrecorded CLI was run");
            assert!(!bin.join(cli::RECORD).exists());
            assert!(!bin.join(cli::LOCK).exists());

            // Nor when the user asks for it to be updated: release 0.1.57
            // published other bytes, so it is neither run nor replaced.
            let (calls, fail) = (std::cell::Cell::new(0), std::cell::Cell::new(false));
            let fetch = fetch_from(&calls, &fail);
            let earlier = cli::earlier_install(&bin.join(cli::CLI)).unwrap().unwrap();
            assert_eq!(
                repair_cli(&earlier, &Version::new(0, 1, 58), &fetch).unwrap(),
                cli::Sync::NotOurs("it is not the CLI a Threadlane release published")
            );
            assert_eq!(fs::read(bin.join(cli::CLI)).unwrap(), before);
            assert!(!ran.exists(), "the unrecorded CLI was run");
            assert!(!bin.join(cli::RECORD).exists());
        }

        /// A [Fetch] that unpacks a package on `version` and counts calls.
        fn fetch_from<'a>(
            calls: &'a std::cell::Cell<u32>,
            fail: &'a std::cell::Cell<bool>,
        ) -> impl Fn(&Version, &Path) -> Result<PathBuf> + 'a {
            |version, staging| {
                calls.set(calls.get() + 1);
                ensure!(!fail.get(), "Cannot reach Threadlane releases");
                let unpacked = staging.join("unpacked");
                package(&unpacked, &version.to_string());
                Ok(unpacked)
            }
        }

        #[test]
        fn the_first_start_after_an_old_updater_catches_the_cli_up() {
            // An updater from before CLI syncing replaced only the desktop:
            // the recorded CLI is still on 0.1.57 when 0.1.58 starts.
            let dir = tempfile::tempdir().unwrap();
            let bin = dir.path().join("bin");
            installed(&bin, "0.1.57");
            fs::write(bin.join("threadlane-desktop"), "desktop 0.1.58").unwrap();
            let target = bin.join(cli::CLI);
            let (calls, fail) = (std::cell::Cell::new(0), std::cell::Cell::new(true));
            let fetch = fetch_from(&calls, &fail);
            let current = Version::new(0, 1, 58);

            // Offline at first: an error to show, the CLI as it was.
            let before = fs::read(&target).unwrap();
            assert!(reconcile_cli(&target, &current, &fetch).is_err());
            assert_eq!(fs::read(&target).unwrap(), before);

            // The next start tries the same version again and succeeds.
            fail.set(false);
            assert_eq!(
                reconcile_cli(&target, &current, &fetch).unwrap(),
                Some(cli::Sync::Updated {
                    from: Version::new(0, 1, 57),
                    to: current.clone()
                })
            );
            assert_eq!(
                fs::read_to_string(bin.join(cli::RECORD)).unwrap(),
                cli::record_line(&target, "0.1.58")
            );
            // Then it is current, and later starts fetch nothing.
            assert_eq!(reconcile_cli(&target, &current, &fetch).unwrap(), None);
            assert_eq!(calls.get(), 2);
        }

        #[test]
        fn an_older_installers_cli_is_updated_once_the_user_asks() {
            // The layout install.sh on main left: desktop, hub and the
            // 0.1.57 release's CLI, no record. The app updated itself to
            // 0.1.58.
            let dir = tempfile::tempdir().unwrap();
            let bin = dir.path().join("bin");
            installed_earlier(&bin, "0.1.57");
            fs::write(bin.join("threadlane-desktop"), "desktop 0.1.58").unwrap();
            let target = bin.join(cli::CLI);
            let (calls, fail) = (std::cell::Cell::new(0), std::cell::Cell::new(false));
            let fetch = fetch_from(&calls, &fail);
            let current = Version::new(0, 1, 58);

            // At start it is only reported, never run or fetched for.
            assert_eq!(
                reconcile_cli(&target, &current, &fetch).unwrap(),
                Some(cli::Sync::EarlierInstall)
            );
            assert_eq!(calls.get(), 0);
            // Asked to, the app finds it is release 0.1.57's CLI, brings
            // it to its build and records it.
            let earlier = cli::earlier_install(&target).unwrap().unwrap();
            assert_eq!(
                repair_cli(&earlier, &current, &fetch).unwrap(),
                cli::Sync::Updated {
                    from: Version::new(0, 1, 57),
                    to: current.clone()
                }
            );
            assert_eq!(
                fs::read_to_string(bin.join(cli::RECORD)).unwrap(),
                cli::record_line(&target, "0.1.58")
            );
            assert_eq!(reconcile_cli(&target, &current, &fetch).unwrap(), None);

            // One that changed since the user was asked is not fetched for.
            let calls_before = calls.get();
            let changed = dir.path().join("changed");
            installed_earlier(&changed, "0.1.57");
            let earlier = cli::earlier_install(&changed.join(cli::CLI))
                .unwrap()
                .unwrap();
            cli(&changed.join(cli::CLI), "0.1.40");
            assert_eq!(
                repair_cli(&earlier, &current, &fetch).unwrap(),
                cli::Sync::NotOurs(cli::CHANGED_SINCE_ASKED)
            );
            assert_eq!(calls.get(), calls_before);
        }

        #[test]
        fn a_repair_asked_again_after_adopting_the_cli_finishes_it() {
            let dir = tempfile::tempdir().unwrap();
            let bin = dir.path().join("bin");
            installed_earlier(&bin, "0.1.57");
            let target = bin.join(cli::CLI);
            let earlier = cli::earlier_install(&target).unwrap().unwrap();
            // A first repair adopted it, as a record line for that very
            // file, and then stopped before replacing it.
            fs::write(bin.join(cli::RECORD), cli::record_line(&target, "0.1.57")).unwrap();
            let (calls, fail) = (std::cell::Cell::new(0), std::cell::Cell::new(false));
            let fetch = fetch_from(&calls, &fail);
            let current = Version::new(0, 1, 58);
            assert_eq!(
                repair_cli(&earlier, &current, &fetch).unwrap(),
                cli::Sync::Updated {
                    from: Version::new(0, 1, 57),
                    to: current.clone()
                }
            );
            assert_eq!(
                fs::read_to_string(bin.join(cli::RECORD)).unwrap(),
                cli::record_line(&target, "0.1.58")
            );
            // Asked again once it is current: nothing to fetch.
            let before = calls.get();
            assert_eq!(
                repair_cli(&earlier, &current, &fetch).unwrap(),
                cli::Sync::NotOurs(cli::CHANGED_SINCE_ASKED)
            );
            assert_eq!(calls.get(), before);
        }

        #[test]
        fn a_release_that_is_not_published_is_no_match_but_a_failed_check_is_an_error() {
            let dir = tempfile::tempdir().unwrap();
            let staging = dir.path().join("staging");
            fs::create_dir(&staging).unwrap();
            let missing: Fetch = &|_, _| Err(NoRelease("It is not published").into());
            assert_eq!(
                published_cli(missing, &Version::new(0, 1, 3)).unwrap(),
                None
            );
            let offline: Fetch = &|_, _| bail!("Cannot reach Threadlane releases");
            assert!(published_cli(offline, &Version::new(0, 1, 3)).is_err());
        }

        #[test]
        fn a_start_fetches_nothing_for_a_cli_it_must_leave() {
            let (calls, fail) = (std::cell::Cell::new(0), std::cell::Cell::new(false));
            let fetch = fetch_from(&calls, &fail);
            let current = Version::new(0, 1, 58);
            let dir = tempfile::tempdir().unwrap();

            // Newer than this build: never downgraded.
            let newer = dir.path().join("newer");
            installed(&newer, "0.1.59");
            let before = fs::read(newer.join(cli::CLI)).unwrap();
            assert_eq!(
                reconcile_cli(&newer.join(cli::CLI), &current, &fetch).unwrap(),
                None
            );
            assert_eq!(fs::read(newer.join(cli::CLI)).unwrap(), before);

            // Changed since it was recorded.
            let changed = dir.path().join("changed");
            installed(&changed, "0.1.57");
            cli(&changed.join(cli::CLI), "0.1.40");
            assert_eq!(
                reconcile_cli(&changed.join(cli::CLI), &current, &fetch).unwrap(),
                None
            );

            // An older installer's, never run: the user is told how to let
            // the app keep it updated.
            let earlier = dir.path().join("earlier");
            installed_earlier(&earlier, "0.1.57");
            let ran = dir.path().join("ran");
            watched_cli(&earlier.join(cli::CLI), "0.1.57", &ran);
            assert_eq!(
                reconcile_cli(&earlier.join(cli::CLI), &current, &fetch).unwrap(),
                Some(cli::Sync::EarlierInstall)
            );
            assert!(!ran.exists());

            // No CLI there.
            let none = dir.path().join("none");
            fs::create_dir(&none).unwrap();
            assert_eq!(
                reconcile_cli(&none.join(cli::CLI), &current, &fetch).unwrap(),
                None
            );
            assert_eq!(calls.get(), 0);
        }
    }
}
