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
        let name = match self {
            Self::Desktop => "threadlane-desktop",
            Self::Hub => "threadlane-hub",
        };
        ensure!(
            executable.file_name().is_some_and(|file| file == name) && executable.is_file(),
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
        replace_executable(&unpacked, &target, self == Self::Desktop, &release_cli_hash)?;
        Ok(target)
    }
}

/// Replaces the executable `target` with its namesake in the unpacked
/// package. With `with_cli`, the package's CLI beside `target`, where
/// `install.sh` put it, is brought to the package's build first: should
/// that fail, `target` stays on its old build, so the same release is
/// offered again and the CLI is never stranded on the old one. `official`
/// checks a CLI an installer from before the CLI record wrote.
fn replace_executable(
    unpacked: &Path,
    target: &Path,
    with_cli: bool,
    official: cli::Official,
) -> Result<()> {
    let binary = unpacked.join(target.file_name().context("Missing executable name")?);
    let metadata = fs::symlink_metadata(&binary)?;
    ensure!(
        metadata.is_file() && metadata.len() > 0,
        "The release executable is missing"
    );
    if with_cli {
        let cli = unpacked.join(cli::CLI);
        cli::packaged(&cli)?;
        cli::sync_with(&cli, &target.with_file_name(cli::CLI), official)
            .context("Cannot update the threadlane CLI beside the app")?;
    }
    fs::set_permissions(
        &binary,
        Permissions::from_mode(fs::metadata(target)?.permissions().mode() & 0o777),
    )?;
    File::open(&binary)?.sync_all()?;
    fs::rename(binary, target).context("Cannot replace the installed executable")?;
    Ok(())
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
    let response = agent
        .get(url)
        .call()
        .context("Cannot reach Threadlane releases")?;
    Ok(response.into_body().into_reader())
}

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

/// The SHA-256 of the `threadlane` CLI in this platform's package of
/// release `version`, as published: the package is checked against that
/// release's signed manifest, as an update's is. `None` when the release
/// has no package for this platform or its package holds no CLI.
pub fn release_cli_hash(version: &Version) -> Result<Option<String>> {
    let (platform, extension) = platform()?;
    let manifest = signed_manifest(&format!("{RELEASES}/download/v{version}/{MANIFEST}"))?;
    ensure!(
        Version::parse(&manifest.version)? == *version,
        "The release manifest is for another version"
    );
    let name = package_name(&manifest.version, platform, extension);
    let Some(checksum) = manifest.packages.get(&name) else {
        return Ok(None);
    };
    let staging = tempfile::tempdir().context("Cannot stage the release package")?;
    let archive = staging.path().join(&name);
    fetch_package(
        &format!("{RELEASES}/download/v{version}/{name}"),
        checksum,
        &archive,
    )?;
    packaged_cli_hash(&unpack(&archive, staging.path())?)
}

/// The hash of the CLI in an unpacked package, if it holds one.
fn packaged_cli_hash(unpacked: &Path) -> Result<Option<String>> {
    let cli = unpacked.join(cli::CLI);
    match fs::symlink_metadata(&cli) {
        Ok(metadata) if metadata.file_type().is_file() => cli::digest(&cli).map(Some),
        Ok(_) => Ok(None),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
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

        /// No release publishes a CLI: an unrecorded one is never adopted.
        fn no_release(_: &Version) -> Result<Option<String>> {
            Ok(None)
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
            replace_executable(
                &unpacked,
                &bin.join("threadlane-desktop"),
                true,
                &no_release,
            )
            .unwrap();
            assert_eq!(
                fs::read_to_string(bin.join("threadlane-desktop")).unwrap(),
                "desktop 0.1.58"
            );
            assert_eq!(fs::read(bin.join(cli::CLI)).unwrap(), packaged);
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
            assert!(replace_executable(&unpacked, &target, true, &no_release).is_err());
            assert_eq!(fs::read_to_string(&target).unwrap(), "desktop 0.1.57");
            assert_eq!(fs::read(bin.join(cli::CLI)).unwrap(), before);

            // A package without a CLI is refused the same way.
            fs::remove_file(unpacked.join(cli::CLI)).unwrap();
            assert!(replace_executable(&unpacked, &target, true, &no_release).is_err());
            assert_eq!(fs::read_to_string(&target).unwrap(), "desktop 0.1.57");

            // Once the CLI can be updated, the same release applies.
            package(&unpacked, "0.1.58");
            replace_executable(&unpacked, &target, true, &no_release).unwrap();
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
            assert!(replace_executable(&unpacked, &target, true, &no_release).is_err());
            assert_eq!(fs::read_to_string(&target).unwrap(), "desktop 0.1.57");
            assert_eq!(fs::read(bin.join(cli::CLI)).unwrap(), before);

            // A folder with no record at all is not ours: the desktop updates
            // and the CLI is left alone.
            fs::remove_dir(bin.join(cli::RECORD)).unwrap();
            replace_executable(&unpacked, &target, true, &no_release).unwrap();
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
            replace_executable(
                &unpacked,
                &custom.join("threadlane-desktop"),
                true,
                &no_release,
            )
            .unwrap();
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
            replace_executable(&unpacked, &bin.join("threadlane-hub"), false, &no_release).unwrap();
            assert_eq!(fs::read(bin.join(cli::CLI)).unwrap(), before);
        }

        /// An install folder as an installer from before the CLI record
        /// left it: the desktop, the hub and the release's CLI on `version`.
        fn installed_earlier(dir: &Path, version: &str) {
            installed(dir, version);
            fs::remove_file(dir.join(cli::RECORD)).unwrap();
            fs::write(dir.join("threadlane-hub"), format!("hub {version}")).unwrap();
        }

        #[test]
        fn the_first_update_adopts_a_cli_an_earlier_installer_wrote() {
            let dir = tempfile::tempdir().unwrap();
            let bin = dir.path().join("bin");
            installed_earlier(&bin, "0.1.57");
            let published = cli::digest(&bin.join(cli::CLI)).unwrap();
            let unpacked = dir.path().join("unpacked");
            package(&unpacked, "0.1.58");
            let packaged = fs::read(unpacked.join(cli::CLI)).unwrap();
            let asked = std::cell::RefCell::new(Vec::new());
            let official = |version: &Version| {
                asked.borrow_mut().push(version.clone());
                Ok(Some(published.clone()))
            };
            let target = bin.join("threadlane-desktop");
            replace_executable(&unpacked, &target, true, &official).unwrap();
            assert_eq!(*asked.borrow(), [Version::new(0, 1, 57)]);
            assert_eq!(fs::read_to_string(&target).unwrap(), "desktop 0.1.58");
            assert_eq!(fs::read(bin.join(cli::CLI)).unwrap(), packaged);
            // Recorded now, so later updates need no release check.
            assert_eq!(
                fs::read_to_string(bin.join(cli::RECORD)).unwrap(),
                cli::record_line(&bin.join(cli::CLI), "0.1.58")
            );
            package(&unpacked, "0.1.59");
            replace_executable(&unpacked, &target, true, &no_release).unwrap();
            assert_eq!(
                fs::read(bin.join(cli::CLI)).unwrap(),
                fs::read(unpacked.join(cli::CLI)).unwrap()
            );
        }

        #[test]
        fn an_earlier_cli_its_release_did_not_publish_is_left_alone() {
            let dir = tempfile::tempdir().unwrap();
            let bin = dir.path().join("bin");
            installed_earlier(&bin, "0.1.57");
            let before = fs::read(bin.join(cli::CLI)).unwrap();
            let unpacked = dir.path().join("unpacked");
            package(&unpacked, "0.1.58");
            let target = bin.join("threadlane-desktop");
            // Someone's own build claiming 0.1.57: not what 0.1.57 published.
            let other = |_: &Version| Ok(Some("0".repeat(64)));
            replace_executable(&unpacked, &target, true, &other).unwrap();
            assert_eq!(fs::read_to_string(&target).unwrap(), "desktop 0.1.58");
            assert_eq!(fs::read(bin.join(cli::CLI)).unwrap(), before);
            assert!(!bin.join(cli::RECORD).exists());
        }

        #[test]
        fn an_earlier_cli_whose_release_cannot_be_checked_waits_for_the_next_update() {
            let dir = tempfile::tempdir().unwrap();
            let bin = dir.path().join("bin");
            installed_earlier(&bin, "0.1.57");
            let before = fs::read(bin.join(cli::CLI)).unwrap();
            let published = cli::digest(&bin.join(cli::CLI)).unwrap();
            let unpacked = dir.path().join("unpacked");
            package(&unpacked, "0.1.58");
            let target = bin.join("threadlane-desktop");
            let offline = |_: &Version| anyhow::bail!("Cannot reach Threadlane releases");
            replace_executable(&unpacked, &target, true, &offline).unwrap();
            assert_eq!(fs::read(bin.join(cli::CLI)).unwrap(), before);
            assert!(!bin.join(cli::RECORD).exists());
            // The next update checks again and brings it along.
            package(&unpacked, "0.1.59");
            let online = |_: &Version| Ok(Some(published.clone()));
            replace_executable(&unpacked, &target, true, &online).unwrap();
            assert_eq!(
                fs::read(bin.join(cli::CLI)).unwrap(),
                fs::read(unpacked.join(cli::CLI)).unwrap()
            );
        }

        #[test]
        fn an_unrecorded_cli_without_the_hub_beside_it_is_never_checked() {
            let dir = tempfile::tempdir().unwrap();
            let bin = dir.path().join("bin");
            installed_earlier(&bin, "0.1.57");
            fs::remove_file(bin.join("threadlane-hub")).unwrap();
            let before = fs::read(bin.join(cli::CLI)).unwrap();
            let unpacked = dir.path().join("unpacked");
            package(&unpacked, "0.1.58");
            let asked = |_: &Version| -> Result<Option<String>> { panic!("asked") };
            replace_executable(&unpacked, &bin.join("threadlane-desktop"), true, &asked).unwrap();
            assert_eq!(fs::read(bin.join(cli::CLI)).unwrap(), before);
            assert!(!bin.join(cli::LOCK).exists());
        }

        #[test]
        fn finds_the_cli_in_an_unpacked_package() {
            let dir = tempfile::tempdir().unwrap();
            assert_eq!(packaged_cli_hash(dir.path()).unwrap(), None);
            cli(&dir.path().join(cli::CLI), "0.1.57");
            assert_eq!(
                packaged_cli_hash(dir.path()).unwrap(),
                Some(cli::digest(&dir.path().join(cli::CLI)).unwrap())
            );
        }
    }
}
