use facet::Facet;
use std::fmt::Debug;
use std::fmt::Formatter;
use std::fmt::{self};
use uuid::Uuid;

/// The capability issued to the connector for one successful claim.
#[derive(Clone, Copy, Eq, Facet, PartialEq)]
#[facet(opaque, proxy = String)]
pub(super) struct ClaimId(Uuid);

impl ClaimId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl TryFrom<String> for ClaimId {
    type Error = uuid::Error;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Uuid::parse_str(&value).map(Self)
    }
}

impl From<&ClaimId> for String {
    fn from(id: &ClaimId) -> Self {
        id.0.to_string()
    }
}

impl Debug for ClaimId {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.debug_struct("ClaimId").finish_non_exhaustive()
    }
}
