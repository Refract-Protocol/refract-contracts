use std::process::Command;

fn xtask_bin() -> &'static str {
    env!("CARGO_BIN_EXE_xtask")
}

#[test]
fn operator_help_exits_zero_and_prints_plain_usage() {
    let output = Command::new(xtask_bin())
        .args(["operator", "--help"])
        .output()
        .expect("failed to run xtask");

    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).expect("stdout was not UTF-8");
    assert!(stdout.contains("Usage: xtask operator"));
    assert!(!stdout.contains('\u{1b}'));
}

#[test]
fn operator_subcommand_help_exits_zero() {
    let output = Command::new(xtask_bin())
        .args(["operator", "run", "-h"])
        .output()
        .expect("failed to run xtask");

    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).expect("stdout was not UTF-8");
    assert!(stdout.contains("Usage: xtask operator run"));
    assert!(!stdout.contains('\u{1b}'));
}

#[test]
fn operator_unknown_flag_exits_nonzero() {
    let output = Command::new(xtask_bin())
        .args(["operator", "run", "--definitely-unknown"])
        .output()
        .expect("failed to run xtask");

    assert!(!output.status.success());
}
