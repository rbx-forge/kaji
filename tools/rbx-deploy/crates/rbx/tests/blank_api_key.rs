//! A blank `RBX_API_KEY` is no key, against the real binary.
//!
//! `RBX_API_KEY=` in a shell profile or a CI file sets the variable without
//! giving a key, and clap reads it as `Some("")`. Taken at face value, every
//! command that asks `api_key.is_some()` goes on to send an empty `x-api-key`
//! and fails on a 401 that names no cause. `rbx` filters the value once, at the
//! top, so a blank key reads exactly as an unset one everywhere below.

#![allow(clippy::unwrap_used)]

use assert_cmd::Command;

/// What a command that needs a key says when it has none.
const NO_KEY: &str = "RBX_API_KEY env var is required";

fn stderr_with_key(key: Option<&str>) -> String {
    let dir = tempfile::tempdir().unwrap();
    let places = dir.path().join("rbxplace.toml");
    std::fs::write(&places, "[dev]\nuniverse_id = 100\n").unwrap();

    let mut cmd = Command::cargo_bin("rbx").unwrap();
    match key {
        Some(key) => cmd.env("RBX_API_KEY", key),
        None => cmd.env_remove("RBX_API_KEY"),
    };
    let output = cmd
        .args([
            "--places",
            places.to_str().unwrap(),
            "--env",
            "dev",
            "config",
            "versions",
        ])
        .assert()
        .failure()
        .get_output()
        .clone();
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn an_unset_key_is_reported_as_missing() {
    let stderr = stderr_with_key(None);
    assert!(stderr.contains(NO_KEY), "{stderr}");
}

#[test]
fn an_empty_or_blank_key_reads_as_an_unset_one() {
    for blank in ["", " ", "\t", "  \t "] {
        let stderr = stderr_with_key(Some(blank));
        assert!(stderr.contains(NO_KEY), "{blank:?}: {stderr}");
    }
}
