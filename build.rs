//! Build script to inject Git tag/commit version and compile settings.

use std::process::Command;

fn main() {
    let mut version = format!("v{}", env!("CARGO_PKG_VERSION"));

    // Check if git is available and we are inside a work tree
    let is_git = Command::new("git")
        .args(["rev-parse", "--is-inside-work-tree"])
        .output()
        .is_ok_and(|o| o.status.success());

    if is_git {
        let git_ver = Command::new("git")
            .args([
                "describe",
                "--tags",
                "--always",
                "--dirty",
                "--exclude",
                "pre-release",
            ])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .and_then(|o| String::from_utf8(o.stdout).ok());

        if let Some(git_ver) = git_ver {
            let trimmed = git_ver.trim();
            if !trimmed.is_empty() {
                trimmed.clone_into(&mut version);
            }
        }

        // Rerun build.rs if git head or refs change
        let git_path = |arg: &str| -> Option<std::path::PathBuf> {
            Command::new("git")
                .args(["rev-parse", "--git-path", arg])
                .output()
                .ok()
                .filter(|o| o.status.success())
                .and_then(|o| String::from_utf8(o.stdout).ok())
                .map(|s| std::path::PathBuf::from(s.trim()))
                .filter(|p| p.exists())
        };

        if let Some(head_path) = git_path("HEAD") {
            println!("cargo:rerun-if-changed={}", head_path.display());
        }
        if let Some(heads_path) = git_path("refs/heads") {
            println!("cargo:rerun-if-changed={}", heads_path.display());
        }
        if let Some(tags_path) = git_path("refs/tags") {
            println!("cargo:rerun-if-changed={}", tags_path.display());
        }
    }

    println!("cargo:rustc-env=APP_VERSION={version}");
}
