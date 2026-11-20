use super::MAX_JOB_TEXT_BYTES;
use eyre::bail;
use facet::Facet;
use std::fmt::Debug;
use std::fmt::Formatter;
use std::fmt::{self};

/// Validated prompt text. Debug formatting omits its contents.
#[derive(Clone, Eq, Facet, PartialEq)]
#[facet(opaque, proxy = String)]
pub struct JobPrompt(String);

impl TryFrom<String> for JobPrompt {
    type Error = eyre::Report;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if value.trim().is_empty() || value.len() > MAX_JOB_TEXT_BYTES {
            bail!("Dot job prompt must contain text and be at most {MAX_JOB_TEXT_BYTES} bytes");
        }
        Ok(Self(value))
    }
}

impl AsRef<str> for JobPrompt {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl From<&JobPrompt> for String {
    fn from(value: &JobPrompt) -> Self {
        value.0.clone()
    }
}

impl Debug for JobPrompt {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.debug_struct("JobPrompt").finish_non_exhaustive()
    }
}
