//! Runs the repository's `install.sh` against a fake release, with `curl`
//! and `uname` replaced, to check what it records for the app's CLI updates.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use threadlane_testkit::script::write_executable;

const VERSION: &str = "0.1.99";

struct Release {
    dir: tempfile::TempDir,
}

impl Release {
    /// A Linux x86_64 release package holding `threadlane` and
    /// `threadlane-hub`, and its sums.
    fn new() -> Self {
        Self::for_os(false)
    }

    /// The same release for macOS arm64: its `.zip` is unpacked by a fake
    /// `unzip`, so no zip tool is needed.
    fn macos() -> Self {
        Self::for_os(true)
    }

    fn for_os(macos: bool) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let package = root.join("package");
        fs::create_dir(&package).unwrap();
        write_executable(
            &package.join("threadlane"),
            &format!("#!/bin/sh\necho 'threadlane {VERSION}'\n"),
        );
        write_executable(
            &package.join("threadlane-hub"),
            &format!("#!/bin/sh\necho 'threadlane-hub {VERSION} abc'\n"),
        );
        let release = root.join("release");
        fs::create_dir(&release).unwrap();
        let asset = if macos {
            format!("Threadlane-{VERSION}-macos-arm64.zip")
        } else {
            format!("Threadlane-{VERSION}-linux-x86_64.tar.gz")
        };
        let tar = Command::new("tar")
            .arg("-czf")
            .arg(release.join(&asset))
            .arg("-C")
            .arg(&package)
            .arg("threadlane")
            .arg("threadlane-hub")
            .status()
            .unwrap();
        assert!(tar.success());
        fs::write(
            release.join("SHA256SUMS"),
            format!("{}  {asset}\n", sha256(&release.join(&asset))),
        )
        .unwrap();

        let fakes = root.join("fakes");
        fs::create_dir(&fakes).unwrap();
        if macos {
            write_executable(
                &fakes.join("uname"),
                "#!/bin/sh\ncase \"$1\" in -s) echo Darwin ;; -m) echo arm64 ;; esac\n",
            );
            // `unzip -q <archive> -d <dir>`
            write_executable(
                &fakes.join("unzip"),
                "#!/bin/sh\nexec tar -xzf \"$2\" -C \"$4\"\n",
            );
        } else {
            write_executable(
                &fakes.join("uname"),
                "#!/bin/sh\ncase \"$1\" in -s) echo Linux ;; -m) echo x86_64 ;; esac\n",
            );
        }
        write_executable(
            &fakes.join("curl"),
            &format!(
                "#!/bin/sh\nout=\nwhile [ $# -gt 1 ]; do [ \"$1\" = -o ] && out=$2; shift; done\n\
                 exec cp \"{}/$(basename \"$1\")\" \"$out\"\n",
                release.display()
            ),
        );
        fs::create_dir(root.join("bin")).unwrap();
        fs::create_dir(root.join("home")).unwrap();
        Self { dir }
    }

    /// The release's own CLI, as packaged.
    fn packaged_cli(&self) -> PathBuf {
        self.dir.path().join("package/threadlane")
    }

    fn bin(&self) -> PathBuf {
        self.dir.path().join("bin")
    }

    fn fakes(&self) -> PathBuf {
        self.dir.path().join("fakes")
    }

    fn home(&self) -> PathBuf {
        self.dir.path().join("home")
    }

    fn install(&self) -> Output {
        self.install_into(Some(&self.bin()))
    }

    /// Runs `install.sh` with `THREADLANE_BIN_DIR` set to `bin`, or unset.
    fn install_into(&self, bin: Option<&Path>) -> Output {
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../install.sh");
        let path = format!(
            "{}:{}",
            self.fakes().display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let mut command = Command::new("sh");
        command
            .arg(script)
            .arg(VERSION)
            .env("PATH", path)
            .env("HOME", self.home())
            .env_remove("THREADLANE_BIN_DIR")
            .env("THREADLANE_APP_DIR", self.dir.path().join("apps"));
        if let Some(bin) = bin {
            command.env("THREADLANE_BIN_DIR", bin);
        }
        command.output().unwrap()
    }
}

/// `<device>:<inode>` of the file at `path`.
fn id(path: &Path) -> String {
    use std::os::unix::fs::MetadataExt as _;
    let metadata = fs::symlink_metadata(path).unwrap();
    format!("{}:{}", metadata.dev(), metadata.ino())
}

fn sha256(path: &Path) -> String {
    let out = Command::new("sh")
        .arg("-c")
        .arg("if command -v sha256sum >/dev/null 2>&1; then sha256sum \"$1\"; else shasum -a 256 \"$1\"; fi")
        .arg("sh")
        .arg(path)
        .output()
        .unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout)
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .to_owned()
}

#[test]
fn records_the_cli_it_installed() {
    let release = Release::new();
    let out = release.install();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let cli = release.bin().join("threadlane");
    let record = fs::read_to_string(release.bin().join(".threadlane.sha256")).unwrap();
    assert_eq!(record, format!("{} {VERSION} {}\n", sha256(&cli), id(&cli)));
    assert_eq!(sha256(&cli), sha256(&release.packaged_cli()));
}

#[test]
fn never_records_a_cli_put_in_place_during_a_later_step() {
    let release = Release::new();
    let cli = release.bin().join("threadlane");
    // While the hub is being installed, after the CLI, someone puts their
    // own build where the CLI is.
    let mine = release.dir.path().join("mine");
    write_executable(&mine, "#!/bin/sh\necho 'threadlane 0.0.1-mine'\n");
    write_executable(
        &release.fakes().join("chmod"),
        &format!(
            "#!/bin/sh\ncase \"$2\" in */.threadlane-hub.new) /bin/cp \"{}\" \"{}\" ;; esac\n\
             exec /bin/chmod \"$@\"\n",
            mine.display(),
            cli.display()
        ),
    );
    let out = release.install();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(fs::read(&cli).unwrap(), fs::read(&mine).unwrap());
    let record = fs::read_to_string(release.bin().join(".threadlane.sha256")).unwrap();
    assert!(!record.contains(&sha256(&mine)), "{record}");
    let mut words = record.split_whitespace();
    assert_eq!(words.next(), Some(sha256(&release.packaged_cli()).as_str()));
    assert_eq!(words.next(), Some(VERSION));
    // `cp` wrote over the staged file in place, so it is still the file the
    // record names: the release's hash is what rules it out.
    assert_eq!(words.next(), Some(id(&cli).as_str()));
}

#[test]
fn a_failed_copy_stops_before_recording_a_cli_it_did_not_write() {
    let release = Release::new();
    // Someone's own CLI, already in the bin folder.
    let cli = release.bin().join("threadlane");
    write_executable(&cli, "#!/bin/sh\necho 'threadlane 0.0.1-mine'\n");
    let before = fs::read(&cli).unwrap();
    // chmod fails on the staged CLI, so the rename never runs.
    write_executable(
        &release.fakes().join("chmod"),
        "#!/bin/sh\ncase \"$2\" in */.threadlane.new) exit 1 ;; esac\nexec /bin/chmod \"$@\"\n",
    );
    let out = release.install();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("cannot install"));
    assert_eq!(fs::read(&cli).unwrap(), before);
    assert!(!release.bin().join(".threadlane.sha256").exists());
    assert!(!release.bin().join(".threadlane.new").exists());
}

#[test]
fn the_app_updates_only_the_very_cli_it_installed() {
    use threadlane_updater::cli::{Sync, sync};

    let release = Release::new();
    let out = release.install();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let cli = release.bin().join("threadlane");
    let newer = release.dir.path().join("newer");
    write_executable(&newer, "#!/bin/sh\necho 'threadlane 0.1.100'\n");

    // A byte-identical copy of the release's CLI, put there by another tool.
    let before = fs::read(&cli).unwrap();
    let copy = release.dir.path().join("copy");
    fs::copy(&cli, &copy).unwrap();
    fs::rename(&copy, &cli).unwrap();
    assert!(matches!(sync(&newer, &cli).unwrap(), Sync::NotOurs(_)));
    assert_eq!(fs::read(&cli).unwrap(), before);

    // The CLI install.sh wrote is updated.
    let out = release.install();
    assert!(out.status.success());
    assert!(matches!(sync(&newer, &cli).unwrap(), Sync::Updated { .. }));
    assert_eq!(fs::read(&cli).unwrap(), fs::read(&newer).unwrap());
}

#[test]
fn lists_each_macos_bin_folder_for_the_app() {
    use threadlane_updater::cli::{DIRS, Sync, sync, targets};

    let release = Release::macos();
    // A custom THREADLANE_BIN_DIR install, then a default one, then the
    // custom one again.
    for bin in [Some(release.bin()), None, Some(release.bin())] {
        let out = release.install_into(bin.as_deref());
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let custom = release.bin().join("threadlane");
    let default = release.home().join(".local/bin/threadlane");
    let listed = fs::read_to_string(release.home().join(DIRS)).unwrap();
    let canonical = |path: &Path| fs::canonicalize(path).unwrap().display().to_string();
    assert_eq!(
        listed,
        format!(
            "{}\n{}\n",
            canonical(&release.bin()),
            canonical(&release.home().join(".local/bin"))
        )
    );

    // The app finds both and brings each, recorded on its own, to its build.
    let newer = release.dir.path().join("newer");
    write_executable(&newer, "#!/bin/sh\necho 'threadlane 0.1.100'\n");
    let found = targets(&release.home(), &listed);
    for cli in [&custom, &default] {
        let cli = fs::canonicalize(cli).unwrap();
        assert!(
            found
                .iter()
                .any(|target| target.canonicalize().ok().as_ref() == Some(&cli)),
            "{found:?}"
        );
    }
    let mut updated = 0;
    for target in &found {
        match sync(&newer, target).unwrap() {
            Sync::Updated { .. } => updated += 1,
            Sync::Current => {}
            other => panic!("{}: {other:?}", target.display()),
        }
    }
    assert_eq!(updated, 2);
    assert_eq!(fs::read(&custom).unwrap(), fs::read(&newer).unwrap());
    assert_eq!(fs::read(&default).unwrap(), fs::read(&newer).unwrap());
}

#[test]
fn lists_no_folder_on_linux() {
    let release = Release::new();
    assert!(release.install().status.success());
    assert!(!release.home().join("Library").exists());
}

#[test]
fn waits_for_an_app_updating_the_same_cli() {
    let release = Release::new();
    let lock = fs::File::create(release.bin().join(".threadlane.lock")).unwrap();
    lock.lock().unwrap();
    let installing = std::thread::spawn(move || {
        let out = release.install();
        (release, out)
    });
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(
        !installing.is_finished(),
        "install.sh did not wait for the lock"
    );
    lock.unlock().unwrap();
    let (release, out) = installing.join().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(release.bin().join(".threadlane.sha256").exists());
}

#[test]
fn concurrent_macos_installs_into_other_folders_list_both() {
    use threadlane_updater::cli::DIRS;

    let release = Release::macos();
    // Each move of a new list into place stalls, so without the shared
    // lock both installs read the empty list and the later move drops the
    // earlier one's folder.
    write_executable(
        &release.fakes().join("mv"),
        "#!/bin/sh\nfor last; do :; done\ncase \"$last\" in */cli-dirs) sleep 1 ;; esac\n\
         exec /bin/mv \"$@\"\n",
    );
    let other = release.dir.path().join("other-bin");
    let (first, second) = std::thread::scope(|scope| {
        let first = scope.spawn(|| release.install_into(Some(&release.bin())));
        let second = scope.spawn(|| release.install_into(Some(&other)));
        (first.join().unwrap(), second.join().unwrap())
    });
    for out in [&first, &second] {
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let listed = fs::read_to_string(release.home().join(DIRS)).unwrap();
    let canonical = |path: &Path| fs::canonicalize(path).unwrap().display().to_string();
    let mut lines: Vec<&str> = listed.lines().collect();
    lines.sort_unstable();
    let mut want = vec![canonical(&release.bin()), canonical(&other)];
    want.sort_unstable();
    assert_eq!(lines, want);
    // No staging file is left behind.
    let leftovers: Vec<_> = fs::read_dir(release.home().join(DIRS).parent().unwrap())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name != "cli-dirs" && name != "cli-dirs.lock")
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[test]
fn a_reinstall_that_fails_after_moving_the_cli_still_records_it() {
    use threadlane_updater::cli::{Sync, sync};

    let release = Release::new();
    let out = release.install();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let cli = release.bin().join("threadlane");
    let first = id(&cli);
    // Installing again, the hub's chmod fails once the new CLI is in place.
    write_executable(
        &release.fakes().join("chmod"),
        "#!/bin/sh\ncase \"$2\" in */.threadlane-hub.new) exit 1 ;; esac\nexec /bin/chmod \"$@\"\n",
    );
    let out = release.install();
    assert!(!out.status.success());
    assert_ne!(id(&cli), first, "the new CLI was not moved into place");
    let record = fs::read_to_string(release.bin().join(".threadlane.sha256")).unwrap();
    assert!(
        record.contains(&format!("{} {VERSION} {}", sha256(&cli), id(&cli))),
        "{record}"
    );
    // So the app still keeps the live CLI on its build.
    let newer = release.dir.path().join("newer");
    write_executable(&newer, "#!/bin/sh\necho 'threadlane 0.1.100'\n");
    assert!(matches!(sync(&newer, &cli).unwrap(), Sync::Updated { .. }));
    assert_eq!(fs::read(&cli).unwrap(), fs::read(&newer).unwrap());
}

#[test]
fn a_failed_macos_reinstall_into_a_custom_folder_still_lists_it() {
    use threadlane_updater::cli::{DIRS, Sync, sync, targets};

    let release = Release::macos();
    let out = release.install();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    // As an installer from before the list left it: nothing lists the
    // custom folder.
    fs::remove_file(release.home().join(DIRS)).unwrap();
    let cli = release.bin().join("threadlane");
    let first = id(&cli);
    // Reinstalling, the hub's chmod fails once the new CLI is in place.
    write_executable(
        &release.fakes().join("chmod"),
        "#!/bin/sh\ncase \"$2\" in */.threadlane-hub.new) exit 1 ;; esac\nexec /bin/chmod \"$@\"\n",
    );
    let out = release.install();
    assert!(!out.status.success());
    assert_ne!(id(&cli), first, "the new CLI was not moved into place");
    let record = fs::read_to_string(release.bin().join(".threadlane.sha256")).unwrap();
    assert!(
        record.contains(&format!("{} {VERSION} {}", sha256(&cli), id(&cli))),
        "{record}"
    );
    // The app, which knows the custom folder only from the list, finds the
    // live CLI and keeps it on its build.
    let listed = fs::read_to_string(release.home().join(DIRS)).unwrap();
    let canonical = fs::canonicalize(&cli).unwrap();
    let found: Vec<_> = targets(&release.home(), &listed)
        .into_iter()
        .filter(|target| target.canonicalize().ok().as_ref() == Some(&canonical))
        .collect();
    assert_eq!(found.len(), 1, "{listed}");
    let newer = release.dir.path().join("newer");
    write_executable(&newer, "#!/bin/sh\necho 'threadlane 0.1.100'\n");
    assert!(matches!(
        sync(&newer, &found[0]).unwrap(),
        Sync::Updated { .. }
    ));
    assert_eq!(fs::read(&cli).unwrap(), fs::read(&newer).unwrap());
}
