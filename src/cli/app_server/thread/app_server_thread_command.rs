use crate::cli::app_server::thread::list::AppServerThreadListArgs;
use crate::cli::app_server::thread::resume::AppServerThreadResumeArgs;
use crate::cli::app_server::thread::start::AppServerThreadStartArgs;
use arbitrary::Arbitrary;
use facet::Facet;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
#[repr(u8)]
pub enum AppServerThreadCommand {
    List(AppServerThreadListArgs),
    Start(AppServerThreadStartArgs),
    Resume(AppServerThreadResumeArgs),
}
