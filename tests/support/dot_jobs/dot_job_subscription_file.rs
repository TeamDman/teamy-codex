use std::env;
use std::fs;
use std::fs::File;
use std::path::Path;
use std::path::PathBuf;
use uuid::Uuid;

pub(crate) struct DotJobSubscriptionFile(PathBuf);

impl DotJobSubscriptionFile {
    pub(crate) fn new() -> Self {
        let path = env::temp_dir().join(format!("teamy-codex-dot-{}.json", Uuid::new_v4()));
        File::options()
            .write(true)
            .create_new(true)
            .open(&path)
            .expect("create a test subscription file");
        Self(path)
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for DotJobSubscriptionFile {
    fn drop(&mut self) {
        drop(fs::remove_file(&self.0));
    }
}
