// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! `tpt doctor`: checks the local environment and prints a fix for each problem.
//!
//! Every check is advisory. `tpt doctor` exits non-zero only when a check
//! reports `FAIL`, which at present means the command itself cannot run.

use std::process::{Command, ExitCode};

/// Help text for `tpt doctor`.
pub fn help() -> &'static str {
    "tpt doctor — check this machine for problems that stop tpt from working

USAGE:
    tpt doctor

Checks:
    tpt        the version of this binary
    curl       needed by `tpt pack install|update|check https://...`
    git        `core.autocrlf=true` makes LF files check out as CRLF
    wasm32     the wasm32-unknown-unknown target, for building tpt-c-wasm (needs rustup)

Exit status: 0 when no check fails, 1 when one does.
"
}

/// Outcome of one check.
#[derive(Debug, PartialEq, Eq)]
enum Status {
    Ok,
    Warn,
    Fail,
    /// The check does not apply here (for example, no git repository).
    Skip,
}

impl Status {
    fn label(&self) -> &'static str {
        match self {
            Status::Ok => "OK  ",
            Status::Warn => "WARN",
            Status::Fail => "FAIL",
            Status::Skip => "SKIP",
        }
    }
}

/// One result line: name, status, detail and, when not OK, the fix.
#[derive(Debug)]
struct Check {
    name: &'static str,
    status: Status,
    detail: String,
    fix: Option<String>,
}

/// Run `program args...` and return its trimmed stdout if it exits successfully.
fn capture(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program).args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn check_version() -> Check {
    Check {
        name: "tpt",
        status: Status::Ok,
        detail: format!("version {}", env!("CARGO_PKG_VERSION")),
        fix: None,
    }
}

fn check_curl() -> Check {
    match capture("curl", &["--version"]) {
        Some(text) => Check {
            name: "curl",
            status: Status::Ok,
            detail: text.lines().next().unwrap_or("found").to_string(),
            fix: None,
        },
        None => Check {
            name: "curl",
            status: Status::Warn,
            detail: "not found on PATH".to_string(),
            fix: Some(
                "install curl (it ships with Windows 10 and later, macOS and most Linux distributions), \
                 or pack downloads will fail"
                    .to_string(),
            ),
        },
    }
}

/// Parse the output of `git config --get core.autocrlf` into a check result.
fn autocrlf_check(git_output: Option<String>, inside_repo: bool) -> Check {
    if !inside_repo {
        return Check {
            name: "git",
            status: Status::Skip,
            detail: "not inside a git repository".to_string(),
            fix: None,
        };
    }
    match git_output
        .as_deref()
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("true") => Check {
            name: "git",
            status: Status::Warn,
            detail: "core.autocrlf=true".to_string(),
            fix: Some(
                "run `git config core.autocrlf input`, then re-checkout. Otherwise \
                 `cargo fmt --all --check` fails on every file (see AGENTS.md)"
                    .to_string(),
            ),
        },
        Some(value) => Check {
            name: "git",
            status: Status::Ok,
            detail: format!("core.autocrlf={value}"),
            fix: None,
        },
        None => Check {
            name: "git",
            status: Status::Ok,
            detail: "core.autocrlf not set".to_string(),
            fix: None,
        },
    }
}

fn check_git() -> Check {
    let inside = capture("git", &["rev-parse", "--is-inside-work-tree"]).is_some();
    let value = if inside {
        capture("git", &["config", "--get", "core.autocrlf"])
    } else {
        None
    };
    autocrlf_check(value, inside)
}

/// Parse `rustup target list --installed` output into a check result.
fn wasm_check(installed: Option<String>) -> Check {
    match installed {
        None => Check {
            name: "wasm32",
            status: Status::Skip,
            detail: "rustup not found, so the installed targets are unknown".to_string(),
            fix: None,
        },
        Some(list) if list.lines().any(|l| l.trim() == "wasm32-unknown-unknown") => Check {
            name: "wasm32",
            status: Status::Ok,
            detail: "wasm32-unknown-unknown installed".to_string(),
            fix: None,
        },
        Some(_) => Check {
            name: "wasm32",
            status: Status::Warn,
            detail: "wasm32-unknown-unknown not installed".to_string(),
            fix: Some(
                "run `rustup target add wasm32-unknown-unknown` to build tpt-c-wasm".to_string(),
            ),
        },
    }
}

fn check_wasm() -> Check {
    wasm_check(capture("rustup", &["target", "list", "--installed"]))
}

/// Run every check, in display order.
fn run_checks() -> Vec<Check> {
    vec![check_version(), check_curl(), check_git(), check_wasm()]
}

/// Print the results and return the process exit status.
fn report(checks: &[Check]) -> ExitCode {
    for check in checks {
        println!(
            "[{}] {:<8} {}",
            check.status.label(),
            check.name,
            check.detail
        );
        if let Some(fix) = &check.fix {
            println!("       fix: {fix}");
        }
    }
    if checks.iter().any(|c| c.status == Status::Fail) {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// Entry point for `tpt doctor [ARGS]`.
pub fn run(args: &[String]) -> ExitCode {
    if !args.is_empty() {
        eprintln!("tpt doctor takes no arguments (run `tpt doctor --help`)");
        return ExitCode::FAILURE;
    }
    report(&run_checks())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autocrlf_true_warns_with_a_fix() {
        let check = autocrlf_check(Some("true".to_string()), true);
        assert_eq!(check.status, Status::Warn);
        assert!(check.fix.is_some_and(|f| f.contains("core.autocrlf input")));
    }

    #[test]
    fn autocrlf_input_or_unset_is_ok() {
        assert_eq!(
            autocrlf_check(Some("input".to_string()), true).status,
            Status::Ok
        );
        assert_eq!(autocrlf_check(None, true).status, Status::Ok);
    }

    #[test]
    fn outside_a_repository_the_git_check_is_skipped() {
        assert_eq!(autocrlf_check(None, false).status, Status::Skip);
    }

    #[test]
    fn wasm_target_present_is_ok_and_missing_warns() {
        let present = "x86_64-pc-windows-msvc\nwasm32-unknown-unknown\n".to_string();
        assert_eq!(wasm_check(Some(present)).status, Status::Ok);
        let missing = "x86_64-pc-windows-msvc\n".to_string();
        assert_eq!(wasm_check(Some(missing)).status, Status::Warn);
        assert_eq!(wasm_check(None).status, Status::Skip);
    }

    #[test]
    fn no_check_fails_for_a_normal_environment() {
        // Missing tools only warn or skip, so the command exits successfully.
        let checks = [check_version(), autocrlf_check(None, false)];
        assert!(checks.iter().all(|c| c.status != Status::Fail));
    }
}
