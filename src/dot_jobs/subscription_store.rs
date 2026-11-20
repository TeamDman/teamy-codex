use super::WebhookSubscription;
use chrono::{DateTime, Utc};
use eyre::{Result, eyre};
use facet::Facet;
use reqwest::Url;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use tokio::sync::watch;
use uuid::Uuid;

pub(super) struct SubscriptionStore {
    path: PathBuf,
    removal: watch::Sender<()>,
    pub current: Option<(WebhookSubscription, DateTime<Utc>)>,
}

#[derive(Facet)]
struct StoredSubscription {
    id: String,
    url: String,
    secret: String,
    previous: Option<(String, i64)>,
    expires: i64,
}

impl SubscriptionStore {
    // The operator supplies a file in a private directory. The signing key has
    // to survive refresh and restart, so both files inherit that protection.
    pub fn load(path: PathBuf) -> Result<Self> {
        let metadata = fs::symlink_metadata(&path)
            .map_err(|_error| eyre!("subscription file must already exist"))?;
        if !metadata.is_file() || metadata.len() > 32 * 1024 {
            return Err(eyre!("invalid subscription file"));
        }

        let bytes = fs::read(&path).map_err(|_error| eyre!("could not read subscription file"))?;
        let current = if bytes.iter().all(u8::is_ascii_whitespace) {
            None
        } else {
            let record: Option<StoredSubscription> = facet_json::from_slice(&bytes)
                .map_err(|_error| eyre!("invalid subscription file"))?;
            record.map(StoredSubscription::decode).transpose()?
        };
        Ok(Self {
            path,
            current,
            removal: watch::channel(()).0,
        })
    }

    pub fn active(&self) -> Option<(&WebhookSubscription, DateTime<Utc>)> {
        self.current
            .as_ref()
            .filter(|(_, expires)| *expires > Utc::now())
            .map(|(subscription, expires)| (subscription, *expires))
    }

    pub fn removal_signal(&self) -> watch::Receiver<()> {
        self.removal.subscribe()
    }

    pub fn replace(&mut self, next: Option<(WebhookSubscription, DateTime<Utc>)>) -> Result<()> {
        let record = next.as_ref().map(|(sub, expires)| StoredSubscription {
            id: sub.id.clone(),
            url: sub.url.to_string(),
            secret: sub.encoded_secret(),
            previous: sub.previous_secret(),
            expires: expires.timestamp_millis(),
        });
        let bytes = facet_json::to_string(&record)
            .map_err(|_error| eyre!("could not encode subscription state"))?;
        let temp = self.path.with_extension(format!("{}.tmp", Uuid::new_v4()));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options
            .open(&temp)
            .map_err(|_error| eyre!("could not create subscription state"))?;
        let saved = file
            .write_all(bytes.as_bytes())
            .and_then(|()| file.sync_all());
        drop(file);
        if saved.and_then(|()| fs::rename(&temp, &self.path)).is_err() {
            let _cleanup = fs::remove_file(&temp);
            return Err(eyre!("could not replace subscription state"));
        }
        if next.is_none() {
            self.removal.send_replace(());
        }
        self.current = next;
        Ok(())
    }
}

impl StoredSubscription {
    fn decode(self) -> Result<(WebhookSubscription, DateTime<Utc>)> {
        let expires = DateTime::from_timestamp_millis(self.expires)
            .ok_or_else(|| eyre!("invalid subscription expiration"))?;
        let url = Url::parse(&self.url).map_err(|_error| eyre!("invalid stored callback URL"))?;
        let mut sub = WebhookSubscription::new(self.id, url, &self.secret)?;
        if let Some((secret, until)) = self.previous {
            sub = sub.with_previous_secret(&secret, until)?;
        }
        Ok((sub, expires))
    }
}
