use eyre::bail;
use std::path::Path;

pub(super) fn safe_session_id(id: &str) -> eyre::Result<String> {
    if id.is_empty()
        || id == "."
        || id == ".."
        || id
            .chars()
            .any(|character| character == '\\' || character == '/' || character == ':')
    {
        bail!("Codex session id is not safe as a backup directory name: {id:?}");
    }
    Ok(id.to_owned())
}

pub(super) fn relative_path_string(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

pub(super) fn display_path(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}
