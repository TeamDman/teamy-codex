use crate::cli::chatgpt::transcript::ChatgptTranscriptArgs;
use arbitrary::Arbitrary;
use facet::Facet;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
#[repr(u8)]
pub enum ChatgptCommand {
    Transcript(ChatgptTranscriptArgs),
}
