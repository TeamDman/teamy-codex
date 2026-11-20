use super::inventory_cwd_filter::InventoryCwdFilter;
use eyre::Context;
use eyre::bail;
use std::ffi::OsStr;
use std::path::Path;
use std::path::PathBuf;
use std::path::absolute;

pub(super) fn normalize_cwd_filters(
    raw_filters: &[String],
) -> eyre::Result<Vec<InventoryCwdFilter>> {
    raw_filters
        .iter()
        .map(|input| {
            if input.trim().is_empty() {
                bail!("--cwd-under must not be empty");
            }
            let path = absolute_path(Path::new(normalize_extended_path(input)))?;
            Ok(InventoryCwdFilter {
                input: input.clone(),
                normalized: display_path(&path),
                path,
            })
        })
        .collect()
}

pub(super) fn cwd_matches(cwd: &str, filters: &[InventoryCwdFilter]) -> bool {
    if filters.is_empty() {
        return true;
    }
    let cwd = PathBuf::from(normalize_extended_path(cwd));
    filters
        .iter()
        .any(|filter| path_starts_with(&cwd, &filter.path))
}

fn path_starts_with(path: &Path, base: &Path) -> bool {
    let mut path_components = path.components();
    base.components().all(|base_component| {
        path_components.next().is_some_and(|path_component| {
            component_eq(path_component.as_os_str(), base_component.as_os_str())
        })
    })
}

#[cfg(windows)]
fn component_eq(left: &OsStr, right: &OsStr) -> bool {
    left.to_string_lossy()
        .eq_ignore_ascii_case(&right.to_string_lossy())
}

#[cfg(not(windows))]
fn component_eq(left: &OsStr, right: &OsStr) -> bool {
    left == right
}

pub(super) fn absolute_path(path: &Path) -> eyre::Result<PathBuf> {
    absolute(path).wrap_err_with(|| format!("failed to make path absolute: {}", path.display()))
}

fn normalize_extended_path(path: &str) -> &str {
    path.strip_prefix(r"\\?\").unwrap_or(path)
}

pub(super) fn display_path(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}
