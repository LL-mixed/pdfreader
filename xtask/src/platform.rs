//! Host platform detection for PDFium binary selection.

#[derive(Debug, Clone, Copy)]
pub struct HostPlatform {
    os: &'static str,
    arch: &'static str,
}

impl HostPlatform {
    pub fn detect() -> Option<Self> {
        let os = std::env::consts::OS;
        let arch = std::env::consts::ARCH;
        match (os, arch) {
            ("macos", "aarch64") => Some(Self {
                os: "macos",
                arch: "arm64",
            }),
            ("macos", "x86_64") => Some(Self {
                os: "macos",
                arch: "x64",
            }),
            ("linux", "x86_64") => Some(Self {
                os: "linux",
                arch: "x64",
            }),
            ("linux", "aarch64") => Some(Self {
                os: "linux",
                arch: "arm64",
            }),
            ("windows", "x86_64") => Self::from_lock_key("windows-x64"),
            ("android", "aarch64") => Some(Self {
                os: "android",
                arch: "arm64",
            }),
            _ => None,
        }
    }

    /// Resolve a `HostPlatform` from a pdfium-lock key (e.g. `"android-arm64"`).
    /// Used to fetch a cross target's binary on a different host (e.g. fetching
    /// the Android `.so` from macOS for an Android build).
    pub fn from_lock_key(key: &str) -> Option<Self> {
        match key {
            "macos-arm64" => Some(Self {
                os: "macos",
                arch: "arm64",
            }),
            "macos-x64" => Some(Self {
                os: "macos",
                arch: "x64",
            }),
            "linux-x64" => Some(Self {
                os: "linux",
                arch: "x64",
            }),
            "linux-arm64" => Some(Self {
                os: "linux",
                arch: "arm64",
            }),
            "windows-x64" => Some(Self {
                os: "windows",
                arch: "x64",
            }),
            "android-arm64" => Some(Self {
                os: "android",
                arch: "arm64",
            }),
            _ => None,
        }
    }

    pub fn lock_key(&self) -> &'static str {
        match (self.os, self.arch) {
            ("macos", "arm64") => "macos-arm64",
            ("macos", "x64") => "macos-x64",
            ("linux", "x64") => "linux-x64",
            ("linux", "arm64") => "linux-arm64",
            ("windows", "x64") => "windows-x64",
            ("android", "arm64") => "android-arm64",
            _ => "unknown",
        }
    }

    /// The dynamic library basename this platform expects.
    pub fn matches_library_name(&self, name: &str) -> bool {
        match self.os {
            "macos" => name == "libpdfium.dylib",
            "linux" | "android" => name == "libpdfium.so" || name.starts_with("libpdfium.so."),
            "windows" => name == "pdfium.dll",
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_pdfium_lock_entry_resolves_to_the_dll() {
        let platform = HostPlatform::from_lock_key("windows-x64").unwrap();
        assert_eq!(platform.lock_key(), "windows-x64");
        assert!(platform.matches_library_name("pdfium.dll"));
        assert!(!platform.matches_library_name("pdfium.dll.lib"));
    }
}
