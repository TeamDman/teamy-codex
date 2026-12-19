use super::gate1_broker_config::Gate1BrokerConfig;
use super::gate1_broker_config_status::Gate1BrokerConfigStatus;
use super::gate1_broker_config_update::Gate1BrokerConfigUpdate;
use eyre::Context;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use std::fs;
use std::fs::File;
use std::fs::OpenOptions;
use std::io::ErrorKind;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use std::process;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;

#[derive(Debug)]
pub(crate) struct Gate1BrokerConfigPath(PathBuf);

impl Gate1BrokerConfigPath {
    pub(crate) fn resolve(path: Option<PathBuf>) -> Result<Self> {
        let path = path.map_or_else(Gate1BrokerConfig::default_path, Ok)?;
        ensure!(path.file_name().is_some(), "select a Gate 1 config file");
        Ok(Self(path))
    }

    pub(crate) fn status(&self) -> Result<Gate1BrokerConfigStatus> {
        let config = Gate1BrokerConfig::read(&self.0)?;
        Ok(Gate1BrokerConfigStatus::new(config.as_ref()))
    }

    pub(crate) fn clear(&self) -> Result<Gate1BrokerConfigStatus> {
        if self.parent().try_exists()? {
            let _lock = self.lock()?;
            match fs::remove_file(&self.0) {
                Ok(()) => {}
                Err(error) if error.kind() == ErrorKind::NotFound => {}
                Err(error) => return Err(error).wrap_err("could not clear the Gate 1 config file"),
            }
        }
        Ok(Gate1BrokerConfigStatus::new(None))
    }

    pub(crate) fn update(
        &self,
        update: Gate1BrokerConfigUpdate,
    ) -> Result<Gate1BrokerConfigStatus> {
        fs::create_dir_all(self.parent())
            .wrap_err("could not create the Gate 1 config directory")?;
        let _lock = self.lock()?;
        let stored = Gate1BrokerConfig::read_bytes(&self.0)?;
        let previous = match stored {
            Some(contents) if !update.replaces_all() => Some(Gate1BrokerConfig::parse(&contents)?),
            _ => None,
        };
        let config = update.apply(previous)?;
        self.replace(&config)?;
        Ok(Gate1BrokerConfigStatus::new(Some(&config)))
    }

    fn parent(&self) -> &Path {
        self.0
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
    }

    fn sibling(&self, suffix: &str) -> PathBuf {
        let mut name = self.0.file_name().expect("validated file name").to_owned();
        name.push(suffix);
        self.0.with_file_name(name)
    }

    fn lock(&self) -> Result<File> {
        // Keep the sidecar so concurrent writers always lock the same file.
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.sibling(".lock"))
            .wrap_err("could not open the Gate 1 config lock")?;
        lock.lock().wrap_err("could not lock the Gate 1 config")?;
        Ok(lock)
    }

    fn replace(&self, config: &Gate1BrokerConfig) -> Result<()> {
        static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);
        let bytes = facet_json::to_vec_pretty(config)
            .map_err(|_redacted| eyre!("could not serialize the Gate 1 config"))?;
        let sequence = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let temporary = self.sibling(&format!(".{}-{sequence}.tmp", process::id()));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options
            .open(&temporary)
            .wrap_err("could not stage the Gate 1 config")?;
        let written = file.write_all(&bytes).and_then(|()| file.sync_all());
        drop(file);
        let result = written.and_then(|()| fs::rename(&temporary, &self.0));
        if result.is_err() {
            let _cleanup = fs::remove_file(&temporary);
        }
        result.wrap_err("could not replace the Gate 1 config file")
    }
}
