use super::CommandDetailShellKind;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CommandDetail {
    pub raw_arguments: Option<String>,
    pub command: Option<String>,
    pub shell: CommandDetailShellKind,
    pub workdir: Option<String>,
    pub output: Option<String>,
    pub output_truncated: Option<bool>,
}
