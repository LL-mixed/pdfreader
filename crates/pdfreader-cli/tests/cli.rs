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

#[test]
fn text_extracts_page_content() {
    if std::env::var("PDFIUM_DYNAMIC_LIB_PATH").is_err() {
        eprintln!("skipping: PDFIUM_DYNAMIC_LIB_PATH not set");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let pdf_path = dir.path().join("sample.pdf");
    pdfreader_testkit::single_page_text(&pdf_path, "Hello PDF").unwrap();

    let mut cmd = Command::cargo_bin("pdfreader").unwrap();
    cmd.env(
        "PDFIUM_DYNAMIC_LIB_PATH",
        std::env::var("PDFIUM_DYNAMIC_LIB_PATH").unwrap(),
    )
    .args(["text", pdf_path.to_str().unwrap(), "--page", "1"]);
    let output = cmd.assert().success();
    let stdout = String::from_utf8(output.get_output().stdout.clone()).unwrap();
    assert!(stdout.contains("Hello PDF"), "stdout={}", stdout);
}

#[test]
fn render_writes_valid_png() {
    if std::env::var("PDFIUM_DYNAMIC_LIB_PATH").is_err() {
        eprintln!("skipping: PDFIUM_DYNAMIC_LIB_PATH not set");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let pdf_path = dir.path().join("sample.pdf");
    pdfreader_testkit::single_page_text(&pdf_path, "Hello PDF").unwrap();
    let out_path = dir.path().join("page.png");

    let mut cmd = Command::cargo_bin("pdfreader").unwrap();
    cmd.env(
        "PDFIUM_DYNAMIC_LIB_PATH",
        std::env::var("PDFIUM_DYNAMIC_LIB_PATH").unwrap(),
    )
    .args([
        "render",
        pdf_path.to_str().unwrap(),
        "--page",
        "1",
        "--scale",
        "1.0",
        "--out",
        out_path.to_str().unwrap(),
    ]);
    cmd.assert().success();

    let bytes = std::fs::read(&out_path).unwrap();
    assert!(bytes.starts_with(b"\x89PNG"), "not a PNG");
}

#[test]
fn render_missing_file_fails() {
    let mut cmd = Command::cargo_bin("pdfreader").unwrap();
    cmd.args(["render", "/nonexistent/file.pdf", "--out", "/tmp/x.png"]);
    let output = cmd.assert().failure();
    let stderr = String::from_utf8(output.get_output().stderr.clone()).unwrap();
    assert!(stderr.contains("/nonexistent"));
}
