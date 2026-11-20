use arbitrary::Arbitrary;
use arbitrary::Unstructured;
use facet::Facet;
use std::fmt::Display;
use std::fmt::Formatter;
use std::fmt::{self};
use std::str::FromStr;
use uuid::Uuid;

/// Identifies one job across submission, event delivery and completion.
#[derive(Clone, Copy, Debug, Eq, Facet, Hash, PartialEq)]
#[facet(opaque, proxy = String)]
pub struct JobId(Uuid);

impl JobId {
    pub(super) fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Display for JobId {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.0, f)
    }
}

impl FromStr for JobId {
    type Err = uuid::Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Uuid::parse_str(value).map(Self)
    }
}

impl TryFrom<String> for JobId {
    type Error = uuid::Error;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl From<&JobId> for String {
    fn from(id: &JobId) -> Self {
        id.to_string()
    }
}

impl<'a> Arbitrary<'a> for JobId {
    fn arbitrary(u: &mut Unstructured<'a>) -> arbitrary::Result<Self> {
        Ok(Self(Uuid::from_u128(u128::arbitrary(u)?)))
    }
}
