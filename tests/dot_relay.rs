#![cfg(all(windows, feature = "dot-jobs"))]
//! Exercise the public CLI with disposable routing UUIDs in an isolated temporary
//! settings root. No desktop selection, hosted connector, real subscription,
//! microphone, or transcript is involved.

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::process::Stdio;
use std::process::id;
use std::thread::sleep;
use std::time::Duration;
use std::time::Instant;
use teamy_dot_bridge_protocol::RelayState;
use teamy_dot_bridge_protocol::RelayStatus;
use teamy_dot_bridge_protocol::managed::Endpoint;
use teamy_dot_bridge_protocol::managed::{self};
use uuid::Uuid;

struct Fixture {
    root: PathBuf,
    id: Uuid,
}

impl Fixture {
    fn new() -> eyre::Result<Self> {
        let root = env::temp_dir().join(format!("teamy-dot-relay-test-{}", Uuid::new_v4()));
        fs::create_dir_all(&root)?;
        Ok(Self {
            root,
            id: Uuid::new_v4(),
        })
    }

    fn command(&self, name: &str) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_teamy-codex"));
        command
            .args([
                "--output-format",
                "json",
                "dot-jobs",
                name,
                "--connection",
                &self.id.to_string(),
                "--config-dir",
            ])
            .arg(&self.root);
        command
    }

    fn config(&self, action: &str) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_teamy-codex"));
        command
            .args([
                "--output-format",
                "json",
                "dot-jobs",
                "config",
                action,
                "--config-dir",
            ])
            .arg(&self.root);
        command
    }

    fn run(&self, name: &str) -> eyre::Result<RelayStatus> {
        let output = self.command(name).output()?;
        eyre::ensure!(
            output.status.success(),
            "failed {name}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        Ok(facet_json::from_slice(&output.stdout)?)
    }

    fn directory(&self) -> PathBuf {
        self.root.join(self.id.to_string())
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _stopped = self.command("stop").output();
        let _removed = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn concurrent_start_reuse_isolation_stale_restart() -> eyre::Result<()> {
    let a = Fixture::new()?;
    let b = Fixture::new()?;
    fs::create_dir_all(a.directory())?;
    fs::write(Endpoint::file_in(&a.root, a.id), b"stale")?;
    let mut children = Vec::new();
    for _ in 0..5 {
        children.push(a.command("ensure-running").stdout(Stdio::piped()).spawn()?);
    }
    let mut owner = None;
    for child in children {
        let out = child.wait_with_output()?;
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let status: RelayStatus = facet_json::from_slice(&out.stdout)?;
        assert_eq!(status.state, RelayState::Paired);
        assert!(status.process_id.is_some());
        assert_eq!(*owner.get_or_insert(status), status);
    }
    let first = Endpoint::load_in(&a.root, a.id).unwrap().unwrap();
    let other = b.run("ensure-running")?;
    assert_ne!(other.process_id, Some(first.pid));
    assert_eq!(a.run("relay-status")?, owner.unwrap());
    assert_eq!(a.run("stop")?.state, RelayState::Stopped);
    assert_eq!(b.run("relay-status")?, other);
    first.publish_in(&a.root)?;
    assert_eq!(a.run("ensure-running")?.state, RelayState::Paired);
    let next = Endpoint::load_in(&a.root, a.id).unwrap().unwrap();
    assert_ne!(first.instance, next.instance);
    assert_eq!(a.run("stop")?.state, RelayState::Stopped);
    assert_eq!(a.run("stop")?.state, RelayState::Stopped);
    Ok(())
}

#[test]
fn slow_start_waits_and_cli_selection_is_redacted() -> eyre::Result<()> {
    let fixture = Fixture::new()?;
    let value = fixture.id.to_string();
    let result = fixture
        .config("set")
        .args(["--connection", &value])
        .output()?;
    assert!(result.status.success());
    assert!(!String::from_utf8(result.stdout)?.contains(&value));
    assert_eq!(managed::read_selection(&fixture.root)?, Some(fixture.id));

    let show = fixture.config("show").output()?;
    assert!(show.status.success());
    assert!(!String::from_utf8(show.stdout)?.contains(&value));

    let client = fixture.root.join("tunnel-client.exe");
    fs::write(&client, Uuid::new_v4().as_bytes())?;
    let added = fixture
        .config("set")
        .arg("--wake-client")
        .arg(&client)
        .output()?;
    assert!(added.status.success());
    assert!(!String::from_utf8(added.stdout)?.contains("tunnel-client"));
    assert!(fixture.config("check").output()?.status.success());

    // Updating the tunnel client binary in place must not invalidate configuration.
    fs::write(&client, Uuid::new_v4().as_bytes())?;
    assert!(fixture.config("check").output()?.status.success());

    // Removing the configured tunnel client binary fails offline checks.
    fs::remove_file(&client)?;
    assert!(!fixture.config("check").output()?.status.success());

    assert!(
        fixture
            .config("set")
            .arg("--disable-wake")
            .output()?
            .status
            .success()
    );

    let invalid = fixture
        .config("set")
        .args(["--connection", "../"])
        .output()?;
    assert!(!invalid.status.success());
    assert_eq!(managed::read_selection(&fixture.root)?, Some(fixture.id));

    fs::create_dir_all(fixture.directory())?;
    let owner = fs::File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(fixture.directory().join("owner.lock"))?;
    owner.lock()?;
    let child = fixture
        .command("ensure-running")
        .stdout(Stdio::piped())
        .spawn()?;
    let delay = Duration::from_millis(500);
    let started = Instant::now();
    sleep(delay);
    assert!(
        Endpoint::load_in(&fixture.root, fixture.id)
            .unwrap()
            .is_none()
    );
    drop(owner);
    let done = child.wait_with_output()?;
    assert!(done.status.success() && started.elapsed() >= delay);

    let check = fixture.config("check").output()?;
    assert!(check.status.success());
    let status: RelayStatus = facet_json::from_slice(&check.stdout)?;
    assert_eq!(status.state, RelayState::Paired);

    // Mutating wake settings or clearing selection while the daemon holds owner.lock is refused.
    assert!(
        !fixture
            .config("set")
            .arg("--disable-wake")
            .output()?
            .status
            .success()
    );
    assert!(!fixture.config("clear").output()?.status.success());

    assert_eq!(fixture.run("stop")?.state, RelayState::Stopped);
    assert!(fixture.config("clear").output()?.status.success());
    assert!(managed::read_selection(&fixture.root)?.is_none());
    assert!(!fixture.config("check").output()?.status.success());
    Ok(())
}

#[test]
fn push_cli_validates_input_and_requires_delivery_ready_relay() -> eyre::Result<()> {
    let fixture = Fixture::new()?;

    // Reject empty/whitespace text and sequence 0 immediately.
    let empty = fixture.command("push").arg("   ").output()?;
    assert!(!empty.status.success());
    assert!(
        String::from_utf8_lossy(&empty.stderr).contains("cannot be empty"),
        "{}",
        String::from_utf8_lossy(&empty.stderr)
    );

    let zero_seq = fixture
        .command("push")
        .args(["hello", "--sequence", "0"])
        .output()?;
    assert!(!zero_seq.status.success());
    assert!(
        String::from_utf8_lossy(&zero_seq.stderr).contains("--sequence must be at least 1"),
        "{}",
        String::from_utf8_lossy(&zero_seq.stderr)
    );

    // Reject when relay is stopped.
    let stopped = fixture.command("push").arg("hello").output()?;
    assert!(!stopped.status.success());
    assert!(
        String::from_utf8_lossy(&stopped.stderr).contains("not connected"),
        "{}",
        String::from_utf8_lossy(&stopped.stderr)
    );

    // Reject when relay is only Paired (not DeliveryReady), via both arg and piped stdin.
    assert_eq!(fixture.run("ensure-running")?.state, RelayState::Paired);
    let paired_only = fixture.command("push").arg("hello").output()?;
    assert!(!paired_only.status.success());
    assert!(
        String::from_utf8_lossy(&paired_only.stderr).contains("not delivery ready"),
        "{}",
        String::from_utf8_lossy(&paired_only.stderr)
    );

    let mut piped = fixture
        .command("push")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if let Some(mut stdin) = piped.stdin.take() {
        use std::io::Write;
        stdin.write_all(b"piped message")?;
    }
    let piped_out = piped.wait_with_output()?;
    assert!(!piped_out.status.success());
    assert!(
        String::from_utf8_lossy(&piped_out.stderr).contains("not delivery ready"),
        "{}",
        String::from_utf8_lossy(&piped_out.stderr)
    );

    assert_eq!(fixture.run("stop")?.state, RelayState::Stopped);
    Ok(())
}

#[test]
fn wrong_identity_never_reuses_or_stops_live_owner() -> eyre::Result<()> {
    let fixture = Fixture::new()?;
    let owner = fixture.run("ensure-running")?;
    let original = Endpoint::load_in(&fixture.root, fixture.id)
        .unwrap()
        .unwrap();
    let mut changed = original.clone();
    for version in [true, false] {
        if version {
            changed.protocol += 1;
        } else {
            changed = original.clone();
            changed.pid = id();
        }
        changed.publish_in(&fixture.root)?;
        let ensure = fixture.command("ensure-running").output()?;
        let stop = fixture.command("stop").output()?;
        original.publish_in(&fixture.root)?;
        assert!(!ensure.status.success() && !stop.status.success());
        assert_eq!(fixture.run("relay-status")?, owner);
    }
    Ok(())
}
