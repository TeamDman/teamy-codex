use crate::cli::backup::dir::BackupDirArgs;
use crate::cli::backup::now::BackupNowArgs;
use crate::cli::backup::status::BackupStatusArgs;
use arbitrary::Arbitrary;
use facet::Facet;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
#[repr(u8)]
pub enum BackupCommand {
    Now(BackupNowArgs),
    Dir(BackupDirArgs),
    Status(BackupStatusArgs),
}
