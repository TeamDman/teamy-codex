use crate::cli::app_server::thread::AppServerThreadArgs;
use arbitrary::Arbitrary;
use facet::Facet;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
#[repr(u8)]
pub enum AppServerCommand {
    Thread(AppServerThreadArgs),
}
