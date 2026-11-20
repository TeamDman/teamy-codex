use super::MAX_JOB_TEXT_BYTES;
use eyre::bail;
use facet::Facet;
use std::fmt::Debug;
use std::fmt::Formatter;
use std::fmt::{self};

/// A bounded reply to a Dot job. Debug formatting omits its contents.
#[derive(Clone, Eq, Facet, PartialEq)]
#[facet(opaque, proxy = String)]
pub struct JobReply(String);

impl TryFrom<String> for JobReply {
    type Error = eyre::Report;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if value.len() > MAX_JOB_TEXT_BYTES {
            bail!("Dot job reply must be at most {MAX_JOB_TEXT_BYTES} bytes");
        }
        Ok(Self(value))
    }
}

impl AsRef<str> for JobReply {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl From<&JobReply> for String {
    fn from(value: &JobReply) -> Self {
        value.0.clone()
    }
}

impl Debug for JobReply {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.debug_struct("JobReply").finish_non_exhaustive()
    }
}
