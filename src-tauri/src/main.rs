#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() {
    #[cfg(target_os = "macos")]
    if let Some(framework_dir) = bundled_pdfium_dir() {
        std::env::set_var("PDFIUM_DYNAMIC_LIB_PATH", framework_dir.as_os_str());
    }
    pdfreader_desktop_lib::run();
}

#[cfg(target_os = "macos")]
fn bundled_pdfium_dir() -> Option<std::path::PathBuf> {
    if std::env::var("PDFIUM_DYNAMIC_LIB_PATH").is_ok() {
        return None;
    }
    let exe = std::env::current_exe().ok()?;
    let framework_dir = framework_dir_from_exe(&exe)?;
    if framework_dir.join("libpdfium.dylib").exists() {
        Some(framework_dir)
    } else {
        None
    }
}

#[cfg(target_os = "macos")]
fn framework_dir_from_exe(exe: &std::path::Path) -> Option<std::path::PathBuf> {
    let parent = exe.parent()?;
    let grandparent = parent.parent()?;
    if grandparent.file_name()? != "Contents" || parent.file_name()? != "MacOS" {
        return None;
    }
    Some(grandparent.join("Frameworks"))
}

#[cfg(test)]
mod tests {
    #[test]
    #[cfg(target_os = "macos")]
    fn framework_dir_from_exe_computes_contents_frameworks() {
        let exe = std::path::PathBuf::from("/Applications/pdfreader.app/Contents/MacOS/pdfreader");
        let dir = super::framework_dir_from_exe(&exe).unwrap();
        assert_eq!(
            dir,
            std::path::PathBuf::from("/Applications/pdfreader.app/Contents/Frameworks")
        );
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn framework_dir_from_exe_returns_none_for_non_app_path() {
        let exe = std::path::PathBuf::from("/usr/local/bin/pdfreader");
        assert!(super::framework_dir_from_exe(&exe).is_none());
    }
}
