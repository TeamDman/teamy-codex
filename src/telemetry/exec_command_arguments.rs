use facet::Facet;

#[derive(Debug, Facet)]
pub(super) struct ExecCommandArguments {
    pub(super) cmd: Option<String>,
    pub(super) shell: Option<String>,
    pub(super) workdir: Option<String>,
}
