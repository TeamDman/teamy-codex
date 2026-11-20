use facet::Facet;

#[derive(Facet)]
pub(super) struct VerificationChallenge<'a> {
    #[facet(rename = "type")]
    kind: &'a str,
    challenge: &'a str,
}

impl<'a> VerificationChallenge<'a> {
    pub(super) const fn new(challenge: &'a str) -> Self {
        Self {
            kind: "verification",
            challenge,
        }
    }
}
