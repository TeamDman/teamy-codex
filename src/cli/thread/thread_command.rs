use crate::cli::thread::inventory::ThreadInventoryArgs;
use crate::cli::thread::list::ThreadListArgs;
use crate::cli::thread::message::ThreadMessageArgs;
use arbitrary::Arbitrary;
use facet::Facet;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
#[repr(u8)]
pub enum ThreadCommand {
    Inventory(ThreadInventoryArgs),
    List(ThreadListArgs),
    Message(ThreadMessageArgs),
}
