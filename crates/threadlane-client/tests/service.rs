//! `threadlane hub` and `threadlane space` against a real service run by
//! the `threadlane` binary itself (docs/one-hub-per-machine.md §3).

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};

/// A machine config that keeps the service off the network and away from
/// real agent programs.
fn quiet_machine(home: &Path) {
    std::fs::create_dir_all(home).unwrap();
    std::fs::write(
        home.join("threadlane.toml"),
        "[iroh]\nlocal_discovery = false\n[power]\nkeep_awake = false\n\
         [github]\ngh = \"/nonexistent/gh\"\n[runner]\ndebounce_secs = 0\n\
         [backends.claude]\nprogram = \"/nonexistent/claude\"\n[backends.codex]\nprogram = \"/nonexistent/codex\"\n\
         [backends.antigravity]\nprogram = \"/nonexistent/agy\"\n[backends.opencode]\nprogram = \"/nonexistent/opencode\"\n",
    )
    .unwrap();
}

struct Machine {
    dir: tempfile::TempDir,
}

impl Machine {
    fn new() -> Self {
        let dir = tempfile::Builder::new()
            .prefix("tl")
            .tempdir_in("/tmp")
            .unwrap();
        quiet_machine(&dir.path().join("home"));
        Self { dir }
    }

    fn home(&self) -> PathBuf {
        self.dir.path().join("home")
    }

    fn run(&self, args: &[&str]) -> Output {
        self.run_with_input(args, "")
    }

    fn run_with_input(&self, args: &[&str], input: &str) -> Output {
        use std::io::Write as _;
        let mut child = Command::new(env!("CARGO_BIN_EXE_threadlane"))
            .args(args)
            .env("THREADLANE_HOME", self.home())
            .env("THREADLANE_CLIENT_DIR", self.dir.path().join("client"))
            .env("THREADLANE_LOCAL_DISCOVERY", "off")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    }

    fn ok(&self, args: &[&str]) -> String {
        let output = self.run(args);
        assert!(
            output.status.success(),
            "threadlane {args:?} failed: {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    }

    /// Makes a space whose endpoint stays on loopback.
    fn new_space(&self, name: &str) {
        self.ok(&["space", "new", name]);
        let registry = std::fs::read_to_string(self.home().join("spaces.toml")).unwrap();
        let path = registry
            .lines()
            .rev()
            .find_map(|line| line.strip_prefix("path = "))
            .unwrap()
            .trim_matches('"')
            .to_owned();
        let file = self.home().join(path).join("space.toml");
        let mut text = std::fs::read_to_string(&file).unwrap();
        text.push_str("[iroh]\nbind = \"127.0.0.1:0\"\n");
        std::fs::write(file, text).unwrap();
    }

    fn wait_until(&self, what: &str, done: impl Fn(&Self) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(30);
        while !done(self) {
            assert!(Instant::now() < deadline, "timed out waiting for {what}");
            std::thread::sleep(Duration::from_millis(200));
        }
    }
}

impl Drop for Machine {
    fn drop(&mut self) {
        let _ = self.run(&["hub", "stop"]);
    }
}

#[test]
fn the_primary_runs_its_spaces_with_no_pairing() {
    let machine = Machine::new();
    assert!(!machine.run(&["hub", "status"]).status.success());
    machine.new_space("work");
    assert!(
        machine
            .ok(&["hub", "start"])
            .contains("Threadlane is running here")
    );
    assert!(machine.ok(&["hub", "start"]).contains("already running"));

    // The CLI reaches the space through the registry, with nothing paired.
    machine.wait_until("work to answer", |machine| {
        machine.run(&["projects", "-s", "work"]).status.success()
    });
    assert_eq!(machine.ok(&["space", "list"]), "work  on this computer\n");
    assert!(!machine.dir.path().join("client/hubs.toml").exists());

    // A space made while the service runs starts without a restart.
    machine.new_space("personal");
    machine.wait_until("personal to answer", |machine| {
        machine
            .run(&["projects", "-s", "personal"])
            .status
            .success()
    });
    let status = machine.ok(&["hub", "status"]);
    assert!(status.contains("work  running"), "{status}");
    assert!(status.contains("personal  running"), "{status}");

    // Deleting asks for the name, then stops and removes the space.
    let kept = machine.run_with_input(&["space", "delete", "personal"], "nope\n");
    assert!(!kept.status.success());
    let deleted = machine.run_with_input(&["space", "delete", "personal"], "personal\n");
    assert!(
        deleted.status.success(),
        "{}",
        String::from_utf8_lossy(&deleted.stderr)
    );
    assert!(!machine.ok(&["hub", "status"]).contains("personal"));

    assert!(machine.ok(&["hub", "stop"]).contains("Stopped Threadlane"));
    assert!(machine.ok(&["hub", "stop"]).contains("isn't running"));
    assert_eq!(machine.ok(&["hub", "check"]), "work: ok\n");
}

#[test]
fn old_commands_still_work_and_name_the_new_one() {
    let machine = Machine::new();
    let output = machine.run(&["hub", "list"]);
    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout), "no hubs paired\n");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("`threadlane space list`"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let version = machine.ok(&["hub", "legacy", "--version"]);
    assert!(version.starts_with("threadlane-hub "), "{version}");
}
