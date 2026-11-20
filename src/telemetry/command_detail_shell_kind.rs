/// A missing shell is deliberately distinct from explicit PowerShell or another shell.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CommandDetailShellKind {
    PowerShell(String),
    Other(String),
    Unknown,
}
