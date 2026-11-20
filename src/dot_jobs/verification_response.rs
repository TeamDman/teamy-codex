use facet::Facet;
use subtle::ConstantTimeEq;

#[derive(Facet)]
pub(super) struct VerificationResponse {
    challenge: String,
}

impl VerificationResponse {
    pub(super) fn matches_challenge(&self, challenge: &str) -> bool {
        self.challenge.as_bytes().ct_eq(challenge.as_bytes()).into()
    }
}
