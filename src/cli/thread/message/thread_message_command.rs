use crate::cli::thread::message::list::ThreadMessageListArgs;
use arbitrary::Arbitrary;
use facet::Facet;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
#[repr(u8)]
pub enum ThreadMessageCommand {
    List(ThreadMessageListArgs),
}
