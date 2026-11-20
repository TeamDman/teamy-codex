use eyre::bail;
use facet::Facet;

/// Token subsets are already included in input/output; only those two form total.
#[derive(Facet, Debug, Clone, Default, PartialEq, Eq)]
pub struct UsageTokens {
    pub input_tokens: i64,
    pub cached_input_tokens: i64,
    pub output_tokens: i64,
    pub reasoning_output_tokens: i64,
    pub total_tokens: i64,
}

impl UsageTokens {
    pub(crate) fn validate(&self) -> eyre::Result<()> {
        if [
            self.input_tokens,
            self.cached_input_tokens,
            self.output_tokens,
            self.reasoning_output_tokens,
            self.total_tokens,
        ]
        .iter()
        .any(|n| *n < 0)
            || self.cached_input_tokens > self.input_tokens
            || self.reasoning_output_tokens > self.output_tokens
            || self.input_tokens.checked_add(self.output_tokens) != Some(self.total_tokens)
        {
            bail!(
                "invalid request token breakdown: nonnegative subsets and total=input+output required"
            );
        }
        Ok(())
    }

    pub(crate) fn add(&mut self, rhs: &Self) -> eyre::Result<()> {
        for (left, right) in [
            (&mut self.input_tokens, rhs.input_tokens),
            (&mut self.cached_input_tokens, rhs.cached_input_tokens),
            (&mut self.output_tokens, rhs.output_tokens),
            (
                &mut self.reasoning_output_tokens,
                rhs.reasoning_output_tokens,
            ),
            (&mut self.total_tokens, rhs.total_tokens),
        ] {
            *left = left
                .checked_add(right)
                .ok_or_else(|| eyre::eyre!("usage total overflow"))?;
        }
        Ok(())
    }
}
