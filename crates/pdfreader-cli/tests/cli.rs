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
    assert!(stdout.contains("vocab"));
    assert!(stdout.contains("recent"));
    assert!(stdout.contains("fonts"));
}

#[test]
fn vocabulary_cli_add_lookup_list_and_remove_share_global_store() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");

    let mut add = Command::cargo_bin("pdfreader").unwrap();
    let output = add
        .env("PDFREADER_HOME", &home)
        .args([
            "vocab",
            "add",
            "Geometric scaling",
            "--translation",
            "几何缩放",
        ])
        .assert()
        .success();
    let stdout = String::from_utf8(output.get_output().stdout.clone()).unwrap();
    assert!(stdout.contains("几何缩放"), "stdout={stdout}");
    assert!(home.join("vocabulary.json").is_file());

    let mut lookup = Command::cargo_bin("pdfreader").unwrap();
    let output = lookup
        .env("PDFREADER_HOME", &home)
        .args(["vocab", "lookup", "(GEOMETRIC   scaling)."])
        .assert()
        .success();
    let stdout = String::from_utf8(output.get_output().stdout.clone()).unwrap();
    assert!(stdout.contains("几何缩放"), "stdout={stdout}");

    let mut list = Command::cargo_bin("pdfreader").unwrap();
    let output = list
        .env("PDFREADER_HOME", &home)
        .args(["vocab", "list"])
        .assert()
        .success();
    let stdout = String::from_utf8(output.get_output().stdout.clone()).unwrap();
    assert!(stdout.starts_with('['), "stdout={stdout}");
    assert!(stdout.contains("geometric scaling"), "stdout={stdout}");

    let mut remove = Command::cargo_bin("pdfreader").unwrap();
    let output = remove
        .env("PDFREADER_HOME", &home)
        .args(["vocab", "remove", "geometric scaling"])
        .assert()
        .success();
    let stdout = String::from_utf8(output.get_output().stdout.clone()).unwrap();
    assert!(stdout.contains("几何缩放"), "stdout={stdout}");

    let mut missing = Command::cargo_bin("pdfreader").unwrap();
    missing
        .env("PDFREADER_HOME", &home)
        .args(["vocab", "lookup", "geometric scaling"])
        .assert()
        .success()
        .stdout("null\n");
}

#[test]
fn list_fonts_outputs_curated_array() {
    let mut cmd = Command::cargo_bin("pdfreader").unwrap();
    cmd.arg("fonts");
    let output = cmd.assert().success();
    let stdout = String::from_utf8(output.get_output().stdout.clone()).unwrap();
    assert!(stdout.contains("Helvetica"), "stdout={stdout}");
    assert!(
        stdout.starts_with("["),
        "stdout must be a JSON array, got={stdout}"
    );
}

#[test]
fn list_recent_outputs_empty_by_default() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");

    let mut cmd = Command::cargo_bin("pdfreader").unwrap();
    cmd.env("PDFREADER_HOME", home.to_str().unwrap())
        .arg("recent");
    let output = cmd.assert().success();
    let stdout = String::from_utf8(output.get_output().stdout.clone())
        .unwrap()
        .trim()
        .to_string();
    assert_eq!(
        stdout, "[]",
        "recent must default to empty array, got={stdout}"
    );
}

#[test]
fn open_outputs_session_snapshot() {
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
    .args(["open", pdf_path.to_str().unwrap()]);
    let output = cmd.assert().success();
    let stdout = String::from_utf8(output.get_output().stdout.clone()).unwrap();
    assert!(stdout.contains("\"page_count\": 1"), "stdout={stdout}");
    assert!(stdout.contains("sha256:"), "stdout={stdout}");
    // Default (no flag) open intent must report fullscreen=false so the
    // desktop launcher knows whether to start in fullscreen.
    assert!(
        stdout.contains("\"fullscreen\": false"),
        "open_intent must default to fullscreen=false, stdout={stdout}"
    );
}

#[test]
fn open_fullscreen_flag_propagates_to_intent() {
    if std::env::var("PDFIUM_DYNAMIC_LIB_PATH").is_err() {
        eprintln!("skipping: PDFIUM_DYNAMIC_LIB_PATH not set");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let pdf_path = dir.path().join("fullscreen.pdf");
    pdfreader_testkit::single_page_text(&pdf_path, "Fullscreen intent").unwrap();

    let mut cmd = Command::cargo_bin("pdfreader").unwrap();
    cmd.env(
        "PDFIUM_DYNAMIC_LIB_PATH",
        std::env::var("PDFIUM_DYNAMIC_LIB_PATH").unwrap(),
    )
    .args(["open", pdf_path.to_str().unwrap(), "--fullscreen"]);
    let output = cmd.assert().success();
    let stdout = String::from_utf8(output.get_output().stdout.clone()).unwrap();
    assert!(
        stdout.contains("\"fullscreen\": true"),
        "--fullscreen must propagate to open_intent, stdout={stdout}"
    );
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
fn render_accepts_independent_background_and_foreground_colours() {
    if std::env::var("PDFIUM_DYNAMIC_LIB_PATH").is_err() {
        eprintln!("skipping: PDFIUM_DYNAMIC_LIB_PATH not set");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let pdf_path = dir.path().join("dark.pdf");
    pdfreader_testkit::single_page_text_on_dark(&pdf_path, "Hello PDF").unwrap();
    let background_only = dir.path().join("background-only.png");
    let both_colours = dir.path().join("both-colours.png");
    let pdfium_path = std::env::var("PDFIUM_DYNAMIC_LIB_PATH").unwrap();

    let mut background = Command::cargo_bin("pdfreader").unwrap();
    background
        .env("PDFIUM_DYNAMIC_LIB_PATH", &pdfium_path)
        .args([
            "render",
            pdf_path.to_str().unwrap(),
            "--background",
            "#000000",
            "--out",
            background_only.to_str().unwrap(),
        ])
        .assert()
        .success();

    let mut combined = Command::cargo_bin("pdfreader").unwrap();
    combined
        .env("PDFIUM_DYNAMIC_LIB_PATH", &pdfium_path)
        .args([
            "render",
            pdf_path.to_str().unwrap(),
            "--background",
            "#000000",
            "--foreground",
            "#FF40FF",
            "--out",
            both_colours.to_str().unwrap(),
        ])
        .assert()
        .success();

    let background_bytes = std::fs::read(background_only).unwrap();
    let combined_bytes = std::fs::read(both_colours).unwrap();
    assert!(combined_bytes.starts_with(b"\x89PNG"), "not a PNG");
    assert_ne!(
        background_bytes, combined_bytes,
        "foreground must change the render independently of background"
    );
}

#[test]
fn render_missing_file_fails() {
    let mut cmd = Command::cargo_bin("pdfreader").unwrap();
    cmd.args(["render", "/nonexistent/file.pdf", "--out", "/tmp/x.png"]);
    let output = cmd.assert().failure();
    let stderr = String::from_utf8(output.get_output().stderr.clone()).unwrap();
    assert!(stderr.contains("/nonexistent"));
}

fn pdfium_env() -> Option<(&'static str, String)> {
    std::env::var("PDFIUM_DYNAMIC_LIB_PATH")
        .ok()
        .map(|v| ("PDFIUM_DYNAMIC_LIB_PATH", v))
}

#[test]
fn inspect_outline_outputs_json_tree() {
    let Some((k, v)) = pdfium_env() else {
        eprintln!("skipping: PDFIUM_DYNAMIC_LIB_PATH not set");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let pdf_path = dir.path().join("outline.pdf");
    pdfreader_testkit::outline_pdf(
        &pdf_path,
        3,
        &[
            pdfreader_testkit::OutlineSpec {
                title: "Alpha",
                page: 1,
            },
            pdfreader_testkit::OutlineSpec {
                title: "Omega",
                page: 3,
            },
        ],
    )
    .unwrap();

    let mut cmd = Command::cargo_bin("pdfreader").unwrap();
    cmd.env(k, v.clone())
        .args(["inspect", pdf_path.to_str().unwrap(), "--outline"]);
    let output = cmd.assert().success();
    let stdout = String::from_utf8(output.get_output().stdout.clone()).unwrap();
    assert!(stdout.contains("Alpha"), "stdout={stdout}");
    assert!(stdout.contains("Omega"), "stdout={stdout}");
    assert!(stdout.contains("\"page\": 3"), "stdout={stdout}");
}

#[test]
fn inspect_links_outputs_json() {
    let Some((k, v)) = pdfium_env() else {
        eprintln!("skipping: PDFIUM_DYNAMIC_LIB_PATH not set");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let pdf_path = dir.path().join("links.pdf");
    pdfreader_testkit::internal_link_pdf(&pdf_path).unwrap();

    let mut cmd = Command::cargo_bin("pdfreader").unwrap();
    cmd.env(k, v.clone()).args([
        "inspect",
        pdf_path.to_str().unwrap(),
        "--links",
        "--page",
        "1",
    ]);
    let output = cmd.assert().success();
    let stdout = String::from_utf8(output.get_output().stdout.clone()).unwrap();
    assert!(stdout.contains("https://example.com"), "stdout={stdout}");
    assert!(stdout.contains("\"GoTo\""), "stdout={stdout}");
    assert!(stdout.contains("\"page\": 2"), "stdout={stdout}");
}

#[test]
fn copy_emits_range_text() {
    let Some((k, v)) = pdfium_env() else {
        eprintln!("skipping: PDFIUM_DYNAMIC_LIB_PATH not set");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let pdf_path = dir.path().join("sample.pdf");
    pdfreader_testkit::single_page_text(&pdf_path, "Hello PDF reader").unwrap();

    let mut cmd = Command::cargo_bin("pdfreader").unwrap();
    cmd.env(k, v.clone()).args([
        "copy",
        pdf_path.to_str().unwrap(),
        "--page",
        "1",
        "--range",
        "0:5",
    ]);
    let output = cmd.assert().success();
    let stdout = String::from_utf8(output.get_output().stdout.clone()).unwrap();
    assert_eq!(stdout.trim(), "Hello");
}

#[test]
fn settings_set_then_get_roundtrips() {
    let Some((k, v)) = pdfium_env() else {
        eprintln!("skipping: PDFIUM_DYNAMIC_LIB_PATH not set");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let pdf_path = dir.path().join("sample.pdf");
    pdfreader_testkit::single_page_text(&pdf_path, "Settings").unwrap();
    let home = dir.path().join("home");

    let mut set_cmd = Command::cargo_bin("pdfreader").unwrap();
    set_cmd
        .env(k, v.clone())
        .env("PDFREADER_HOME", home.to_str().unwrap())
        .args([
            "settings",
            "set",
            pdf_path.to_str().unwrap(),
            "--zoom",
            "2.0",
            "--theme",
            "dark",
        ]);
    let set_out = set_cmd.assert().success();
    let set_stdout = String::from_utf8(set_out.get_output().stdout.clone()).unwrap();
    assert!(
        set_stdout.contains("\"zoom\": 2.0"),
        "set stdout={set_stdout}"
    );

    let mut get_cmd = Command::cargo_bin("pdfreader").unwrap();
    get_cmd
        .env(k, v.clone())
        .env("PDFREADER_HOME", home.to_str().unwrap())
        .args(["settings", "get", pdf_path.to_str().unwrap()]);
    let get_out = get_cmd.assert().success();
    let get_stdout = String::from_utf8(get_out.get_output().stdout.clone()).unwrap();
    assert!(
        get_stdout.contains("\"zoom\": 2.0"),
        "get stdout={get_stdout}"
    );
    assert!(
        get_stdout.contains("\"theme\": \"dark\""),
        "get stdout={get_stdout}"
    );

    let paths = pdfreader_store::StorePaths::new(home);
    let transient = pdfreader_store::transient_id_for_path(&pdf_path).unwrap();
    let stable = pdfreader_store::stable_id_from_file(&pdf_path).unwrap();
    pdfreader_store::migrate_document_id(&paths, &transient, &stable).unwrap();
    let migrated = get_cmd.assert().success();
    let response: serde_json::Value =
        serde_json::from_slice(&migrated.get_output().stdout).unwrap();
    assert_eq!(response["document_id"], stable.to_string());
    assert_eq!(response["reading"]["zoom"], 2.0);
}

#[test]
fn settings_set_requires_at_least_one_flag() {
    let dir = tempfile::tempdir().unwrap();
    let pdf_path = dir.path().join("sample.pdf");
    pdfreader_testkit::single_page_text(&pdf_path, "X").unwrap();

    let mut cmd = Command::cargo_bin("pdfreader").unwrap();
    cmd.args(["settings", "set", pdf_path.to_str().unwrap()]);
    let output = cmd.assert().failure();
    let stderr = String::from_utf8(output.get_output().stderr.clone()).unwrap();
    assert!(stderr.contains("at least one"), "stderr={stderr}");
}
