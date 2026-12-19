use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::process::Output;
use std::process::Stdio;
use std::process::id;
use std::sync::OnceLock;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;

fn next_unique_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

fn fields() -> &'static [String; 3] {
    static FIELDS: OnceLock<[String; 3]> = OnceLock::new();
    FIELDS.get_or_init(|| {
        let unique = next_unique_id();
        let base = format!("op://{unique}/{}/", id());
        [
            format!("{unique}@example.test"),
            format!("{base}{unique}"),
            format!("{base}{}", unique + 1),
        ]
    })
}

struct ConfigFixture {
    directory: PathBuf,
}

impl ConfigFixture {
    fn new() -> eyre::Result<Self> {
        let unique = next_unique_id();
        let directory = env::temp_dir().join(format!("teamy-dot-gate1-cli-{}-{unique}", id()));
        fs::create_dir(&directory)?;
        Ok(Self { directory })
    }

    fn path(&self) -> PathBuf {
        self.directory.join("settings").join("dot-gate1.json")
    }

    fn command(&self, action: &str) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_teamy-codex"));
        command
            .args(["--output-format", "json", "dot-gate1", "config", action])
            .arg("--broker-config")
            .arg(self.path())
            .env_remove("DOT_GATE1_BROKER_ACCOUNT")
            .env_remove("DOT_GATE1_BROKER_SECRET_REF");
        command
    }

    fn seed(&self) -> eyre::Result<()> {
        let output = self
            .command("set")
            .args([
                "--account",
                fields()[0].as_str(),
                "--runtime-key-ref",
                fields()[1].as_str(),
                "--tunnel-id-ref",
                fields()[2].as_str(),
            ])
            .output()?;
        let status = Self::status(output)?;
        assert!(status.contains(r#""tunnel_id_ref_configured":true"#));
        Ok(())
    }

    fn status(output: Output) -> eyre::Result<String> {
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stdout = String::from_utf8(output.stdout)?;
        let stderr = String::from_utf8(output.stderr)?;
        for value in [
            fields()[0].as_str(),
            fields()[1].as_str(),
            fields()[2].as_str(),
        ] {
            assert!(!stdout.contains(value) && !stderr.contains(value));
        }
        Ok(stdout.split_whitespace().collect::<String>())
    }
}

impl Drop for ConfigFixture {
    fn drop(&mut self) {
        let _file = fs::remove_file(self.path());
        let _lock = fs::remove_file(self.path().with_extension("json.lock"));
        let _settings = fs::remove_dir(self.directory.join("settings"));
        let _directory = fs::remove_dir(&self.directory);
    }
}

#[test]
fn manage_persisted_gate1_config_without_revealing_references() -> eyre::Result<()> {
    let fixture = ConfigFixture::new()?;
    let missing = ConfigFixture::status(fixture.command("show").output()?)?;
    assert!(missing.contains(r#""account_configured":false"#));
    assert!(!fixture.path().exists());

    assert!(!fixture.command("check").output()?.status.success());
    fixture.seed()?;
    ConfigFixture::status(fixture.command("check").output()?)?;
    let before = fs::read_to_string(fixture.path())?;
    assert!(before.contains(fields()[1].as_str()) && before.contains(fields()[2].as_str()));
    let rejected = fixture
        .command("set")
        .args(["--runtime-key-ref", fields()[2].as_str()])
        .output()?;
    assert!(!rejected.status.success());
    assert!(!String::from_utf8(rejected.stderr)?.contains(fields()[2].as_str()));
    assert_eq!(fs::read_to_string(fixture.path())?, before);

    let removed_id = ConfigFixture::status(
        fixture
            .command("set")
            .arg("--clear-tunnel-id-ref")
            .output()?,
    )?;
    assert!(removed_id.contains(r#""tunnel_id_ref_configured":false"#));
    let remaining = fs::read_to_string(fixture.path())?;
    assert!(remaining.contains(fields()[1].as_str()));
    assert!(!remaining.contains(fields()[2].as_str()));

    let cleared = ConfigFixture::status(fixture.command("clear").output()?)?;
    assert!(cleared.contains(r#""runtime_key_ref_configured":false"#));
    assert!(!fixture.path().exists());
    Ok(())
}

#[test]
fn complete_set_recovers_malformed_saved_settings() -> eyre::Result<()> {
    let fixture = ConfigFixture::new()?;
    let path = fixture.path();
    fs::create_dir_all(path.parent().expect("fixture config directory"))?;
    let damaged = b"{\"account\":\"synthetic-private-metadata\",";
    fs::write(&path, damaged)?;

    let partial = fixture
        .command("set")
        .args([
            "--account",
            fields()[0].as_str(),
            "--runtime-key-ref",
            fields()[1].as_str(),
        ])
        .output()?;
    assert!(!partial.status.success());
    let diagnostic = String::from_utf8(partial.stderr)?;
    assert!(diagnostic.contains("invalid Gate 1 config file"));
    assert!(!diagnostic.contains("synthetic-private-metadata"));
    assert_eq!(fs::read(&path)?, damaged);

    let invalid_replacement = fixture
        .command("set")
        .args([
            "--account",
            fields()[0].as_str(),
            "--runtime-key-ref",
            fields()[1].as_str(),
            "--tunnel-id-ref",
            fields()[1].as_str(),
        ])
        .output()?;
    assert!(!invalid_replacement.status.success());
    assert!(String::from_utf8(invalid_replacement.stderr)?.contains("distinct field references"));
    assert_eq!(fs::read(&path)?, damaged);

    fixture.seed()?;
    let saved = ConfigFixture::status(fixture.command("show").output()?)?;
    assert!(saved.contains(r#""tunnel_id_ref_configured":true"#));
    Ok(())
}

#[test]
fn partial_updates_preserve_each_others_changes() -> eyre::Result<()> {
    let fixture = ConfigFixture::new()?;
    fixture.seed()?;
    let new_account = "updated@example.test";
    let new_id_ref = &format!("{}-new", fields()[2]);

    let updated_account = fixture
        .command("set")
        .args(["--account", new_account])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let updated_id_ref = fixture
        .command("set")
        .args(["--tunnel-id-ref", new_id_ref])
        .output()?;
    ConfigFixture::status(updated_account.wait_with_output()?)?;
    ConfigFixture::status(updated_id_ref)?;

    let saved = fs::read_to_string(fixture.path())?;
    assert!(saved.contains(new_account) && saved.contains(new_id_ref));
    assert!(saved.contains(fields()[1].as_str()));
    Ok(())
}
