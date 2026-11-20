use crate::cli::chatgpt::transcript::from_json::ChatgptTranscriptFromJsonArgs;
use arbitrary::Arbitrary;
use facet::Facet;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
#[repr(u8)]
pub enum ChatgptTranscriptCommand {
    FromJson(ChatgptTranscriptFromJsonArgs),
}
