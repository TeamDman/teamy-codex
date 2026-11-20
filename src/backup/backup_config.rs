use facet::Facet;

#[derive(Facet, Debug)]
pub(super) struct BackupConfig {
    pub(super) destination: String,
}
