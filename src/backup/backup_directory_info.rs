use facet::Facet;

#[derive(Facet, Debug)]
pub struct BackupDirectoryInfo {
    pub source: String,
    pub destination: String,
    pub config_path: String,
    pub configured: bool,
}
