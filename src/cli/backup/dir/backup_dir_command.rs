use crate::cli::backup::dir::set::BackupDirSetArgs;
use crate::cli::backup::dir::show::BackupDirShowArgs;
use arbitrary::Arbitrary;
use facet::Facet;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
#[repr(u8)]
pub enum BackupDirCommand {
    Set(BackupDirSetArgs),
    Show(BackupDirShowArgs),
}
