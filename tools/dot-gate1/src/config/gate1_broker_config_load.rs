use super::Gate1BrokerConfig;
use eyre::Result;
use eyre::eyre;
use std::env;
use std::path::Path;

impl Gate1BrokerConfig {
    pub(crate) fn load(path: Option<&Path>) -> Result<Self> {
        if let Some(path) = path {
            return Self::read(path)?.ok_or_else(|| eyre!("Gate 1 config file was not found"));
        }

        match Self::read(&Self::default_path()?)? {
            Some(config) => Ok(config),
            None => Self::from_environment(),
        }
    }

    fn from_environment() -> Result<Self> {
        let config = Self {
            account: env::var("DOT_GATE1_BROKER_ACCOUNT").map_err(|_redacted| {
                eyre!("configure Gate 1 with teamy-codex dot-gate1 config set or set DOT_GATE1_BROKER_ACCOUNT")
            })?,
            runtime_key_ref: env::var("DOT_GATE1_BROKER_SECRET_REF").map_err(|_redacted| {
                eyre!("set DOT_GATE1_BROKER_SECRET_REF to the approved runtime key field reference")
            })?,
            tunnel_id_ref: None,
        };
        config.validate()?;
        Ok(config)
    }
}

#[cfg(test)]
mod tests {
    use super::Gate1BrokerConfig;
    use eyre::Result;
    use std::env;
    use std::fs;
    use std::path::PathBuf;
    use uuid::Uuid;

    fn generated_refs() -> [String; 3] {
        let base = format!(
            "op://{} {}/{}",
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4()
        );
        [
            format!("{}@example.test", Uuid::new_v4()),
            format!("{base}/{}", Uuid::new_v4()),
            format!("{base}/{}", Uuid::new_v4()),
        ]
    }

    struct Fixture(PathBuf);

    impl Fixture {
        fn new() -> Result<Self> {
            let path = env::temp_dir().join(format!("teamy-gate1-config-test-{}", Uuid::new_v4()));
            fs::create_dir(&path)?;
            Ok(Self(path))
        }

        fn path(&self) -> PathBuf {
            self.0.join("dot-gate1.json")
        }

        fn write(&self, contents: &str) -> Result<()> {
            fs::write(self.path(), contents)?;
            Ok(())
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _cleanup_file = fs::remove_file(self.path());
            let _cleanup_directory = fs::remove_dir(&self.0);
        }
    }

    #[test]
    fn loads_distinct_reference_roles_with_spaces() -> Result<()> {
        let fixture = Fixture::new()?;
        let fields = generated_refs();
        let [account, key_ref, id_ref] = fields.each_ref().map(String::as_str);
        fixture.write(&format!(
            r#"{{"account":"{account}","runtime-key-ref":"{key_ref}","tunnel-id-ref":"{id_ref}"}}"#
        ))?;
        let config = Gate1BrokerConfig::load(Some(&fixture.path()))?;
        assert_eq!(config.account, account);
        assert_eq!(config.runtime_key_ref, key_ref);
        assert_eq!(config.tunnel_id_ref.as_deref(), Some(id_ref));

        let debug = format!("{config:?}");
        assert!(!debug.contains(account) && !debug.contains(key_ref) && !debug.contains(id_ref));

        fixture.write(&format!(
            r#"{{"account":"{account}","runtime-key-ref":"{key_ref}"}}"#
        ))?;
        assert_eq!(
            Gate1BrokerConfig::load(Some(&fixture.path()))?.tunnel_id_ref,
            None
        );
        Ok(())
    }

    #[test]
    fn explicit_missing_and_unreadable_files_fail_closed() -> Result<()> {
        let fixture = Fixture::new()?;
        let missing = Gate1BrokerConfig::load(Some(&fixture.path()))
            .expect_err("missing explicit config must fail");
        assert_eq!(missing.to_string(), "Gate 1 config file was not found");

        let unreadable =
            Gate1BrokerConfig::load(Some(&fixture.0)).expect_err("directory is not a config file");
        assert_eq!(
            unreadable.to_string(),
            "could not read the Gate 1 config file"
        );
        Ok(())
    }

    #[test]
    fn rejects_malformed_config_without_exposing_contents_or_path() -> Result<()> {
        let fixture = Fixture::new()?;
        let marker = "synthetic-private-metadata";
        fixture.write(&format!(r#"{{"account":"{marker}"]}}"#))?;
        let error =
            Gate1BrokerConfig::load(Some(&fixture.path())).expect_err("malformed JSON must fail");
        let diagnostic = format!("{error:?}");
        assert_eq!(error.to_string(), "invalid Gate 1 config file");
        assert!(!diagnostic.contains(marker));
        assert!(!diagnostic.contains(fixture.path().to_string_lossy().as_ref()));
        Ok(())
    }

    #[test]
    fn rejects_invalid_or_duplicate_references_without_echoing_metadata() -> Result<()> {
        let fixture = Fixture::new()?;
        let fields = generated_refs();
        let [account, key_ref, _] = fields.each_ref().map(String::as_str);
        let vault = Uuid::new_v4();
        let item = Uuid::new_v4();
        for reference in [
            format!("op://{vault}/{item}"),
            format!("op://{vault}//{item}"),
            format!("op://{vault}/ /{item}"),
            format!(r"op://{vault}/{item}/Fi\neld"),
        ] {
            fixture.write(&format!(
                r#"{{"account":"{account}","runtime-key-ref":"{reference}"}}"#
            ))?;
            let error = Gate1BrokerConfig::load(Some(&fixture.path()))
                .expect_err("invalid field reference must fail");
            assert!(!format!("{error:?}").contains(account));
            assert!(!format!("{error:?}").contains(&reference));
        }
        fixture.write(&format!(
            r#"{{"account":"{account}","runtime-key-ref":"{key_ref}","tunnel-id-ref":"{key_ref}"}}"#
        ))?;
        let error = Gate1BrokerConfig::load(Some(&fixture.path()))
            .expect_err("the field roles must be distinct");
        assert_eq!(
            error.to_string(),
            "Gate 1 tunnel ID and runtime key require distinct field references"
        );
        assert!(!format!("{error:?}").contains(key_ref));
        Ok(())
    }
}
