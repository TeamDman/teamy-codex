use std::env;
use std::fmt::Arguments;
use std::process::Command;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

fn main() {
    cargo_instruction(format_args!("rerun-if-changed=build.rs"));
    cargo_instruction(format_args!("rerun-if-changed=Cargo.toml"));
    cargo_instruction(format_args!("rerun-if-changed=src"));
    cargo_instruction(format_args!("rerun-if-changed=resources"));

    embed_resource::compile_for_everything("resources/app.rc", embed_resource::NONE)
        .manifest_required()
        .expect("failed to embed resources");

    add_git_metadata_inputs();
    for (name, args) in [
        ("GIT_REVISION", vec!["rev-parse", "--short", "HEAD"]),
        ("GIT_REVISION_FULL", vec!["rev-parse", "HEAD"]),
        ("GIT_BRANCH", vec!["branch", "--show-current"]),
        ("GIT_REPOSITORY_URL", vec!["remote", "get-url", "origin"]),
    ] {
        let value = git_output(&args)
            .or_else(|| match name {
                "GIT_BRANCH" => git_output(&["describe", "--tags", "--exact-match"])
                    .or_else(|| Some("detached".to_owned())),
                "GIT_REPOSITORY_URL" => env::var("CARGO_PKG_REPOSITORY").ok(),
                _ => None,
            })
            .unwrap_or_else(|| String::from("unknown"));
        cargo_instruction(format_args!("rustc-env={name}={value}"));
    }

    let dirty = git_output_allow_empty(&["status", "--short", "--untracked-files=no"]).map_or_else(
        || String::from("unknown"),
        |status| {
            if status.is_empty() {
                "clean".to_owned()
            } else {
                "dirty".to_owned()
            }
        },
    );
    cargo_instruction(format_args!("rustc-env=GIT_WORKTREE_STATUS={dirty}"));
    let dirty_all = git_output_allow_empty(&["status", "--short"]).map_or_else(
        || String::from("unknown"),
        |status| {
            if status.is_empty() {
                "clean".to_owned()
            } else {
                "dirty".to_owned()
            }
        },
    );
    cargo_instruction(format_args!(
        "rustc-env=GIT_WORKTREE_STATUS_ALL={dirty_all}"
    ));

    for (cargo_name, rustc_name) in [("TARGET", "BUILD_TARGET"), ("PROFILE", "BUILD_PROFILE")] {
        let value = env::var(cargo_name).unwrap_or_else(|_| String::from("unknown"));
        cargo_instruction(format_args!("rustc-env={rustc_name}={value}"));
    }
    let rustc_version = Command::new(env::var_os("RUSTC").unwrap_or_else(|| "rustc".into()))
        .arg("--version")
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map_or_else(|| String::from("unknown"), |value| value.trim().to_owned());
    cargo_instruction(format_args!("rustc-env=RUSTC_VERSION={rustc_version}"));

    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock should be after Unix epoch")
        .as_secs();
    cargo_instruction(format_args!("rustc-env=BUILD_TIMESTAMP_UNIX={timestamp}"));
}

fn git_output(args: &[&str]) -> Option<String> {
    git_output_allow_empty(args).filter(|value| !value.is_empty())
}

fn git_output_allow_empty(args: &[&str]) -> Option<String> {
    Command::new("git")
        .args(args)
        .output()
        .ok()
        .and_then(|output| output.status.success().then_some(output.stdout))
        .and_then(|value| String::from_utf8(value).ok())
        .map(|value| value.trim().to_owned())
}

#[expect(
    clippy::disallowed_macros,
    reason = "Cargo consumes build-script instructions from standard output"
)]
fn cargo_instruction(instruction: Arguments<'_>) {
    println!("cargo:{instruction}");
}

fn add_git_metadata_inputs() {
    for name in ["config", "HEAD", "index"] {
        if let Some(path) = git_output(&["rev-parse", "--git-path", name]) {
            cargo_instruction(format_args!("rerun-if-changed={path}"));
        }
    }
    if let Some(head) = git_output(&["symbolic-ref", "--quiet", "HEAD"])
        && let Some(path) = git_output(&["rev-parse", "--git-path", &head])
    {
        cargo_instruction(format_args!("rerun-if-changed={path}"));
    }
}
