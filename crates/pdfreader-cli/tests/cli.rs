use assert_cmd::Command;

#[test]
fn version_outputs_package_version() {
    let mut cmd = Command::cargo_bin("pdfreader").unwrap();
    cmd.arg("--version");
    cmd.assert().success().stdout("pdfreader 0.1.0\n");
}

#[test]
fn help_lists_subcommands() {
    let mut cmd = Command::cargo_bin("pdfreader").unwrap();
    cmd.arg("--help");
    let output = cmd.assert().success();
    let stdout = String::from_utf8(output.get_output().stdout.clone()).unwrap();
    assert!(stdout.contains("open"));
    assert!(stdout.contains("inspect"));
    assert!(stdout.contains("render"));
    assert!(stdout.contains("settings"));
}

#[test]
fn open_subcommand_is_unimplemented() {
    let mut cmd = Command::cargo_bin("pdfreader").unwrap();
    cmd.args(["open", "fixture.pdf", "--page", "1"]);
    let output = cmd.assert().failure();
    let stderr = String::from_utf8(output.get_output().stderr.clone()).unwrap();
    assert!(stderr.contains("not implemented in P0"));
}
