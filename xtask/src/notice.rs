//! Generate a NOTICE file for bundled PDFium binaries.

use crate::lock::PdfiumLock;
use std::fs;
use std::path::Path;

/// Generate a plain-text NOTICE from the information in `pdfium-lock.json`.
pub fn generate(lock: &PdfiumLock) -> String {
    format!(
        "This application bundles PDFium, a PDF rendering engine.\n\
         \n\
         PDFium binaries used by this application:\n\
           Version: {}\n\
           Source: {}\n\
           License: {}\n\
           License URL: {}\n\
         \n\
         PDFium is provided under the BSD-3-Clause license.\n\
         \n\
         Copyright (c) PDFium authors\n\
         All rights reserved.\n\
         \n\
         Redistribution and use in source and binary forms, with or without\n\
         modification, are permitted provided that the following conditions are met:\n\
         \n\
         1. Redistributions of source code must retain the above copyright notice, this\n\
            list of conditions and the following disclaimer.\n\
         \n\
         2. Redistributions in binary form must reproduce the above copyright notice, this\n\
            list of conditions and the following disclaimer in the documentation\n\
            and/or other materials provided with the distribution.\n\
         \n\
         3. Neither the name of the copyright holder nor the names of its\n\
            contributors may be used to endorse or promote products derived from\n\
            this software without specific prior written permission.\n\
         \n\
         THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS \"AS IS\"\n\
         AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE\n\
         IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE\n\
         DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE\n\
         FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL\n\
         DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR\n\
         SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER\n\
         CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,\n\
         OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE\n\
         OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.\n",
        lock.version, lock.source, lock.license, lock.notice_url
    )
}

/// Write the NOTICE to the given path.
pub fn write(lock: &PdfiumLock, path: &Path) -> Result<(), std::io::Error> {
    fs::write(path, generate(lock))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn sample_lock() -> PdfiumLock {
        PdfiumLock {
            version: "1234".to_string(),
            source: "bblanchon/pdfium-binaries".to_string(),
            license: "BSD-3-Clause".to_string(),
            notice_url: "https://example.com/license".to_string(),
            platforms: HashMap::new(),
        }
    }

    #[test]
    fn generate_includes_version_source_and_license() {
        let notice = generate(&sample_lock());
        assert!(notice.contains("Version: 1234"));
        assert!(notice.contains("Source: bblanchon/pdfium-binaries"));
        assert!(notice.contains("License: BSD-3-Clause"));
        assert!(notice.contains("https://example.com/license"));
        assert!(notice.contains("BSD-3-Clause"));
    }

    #[test]
    fn write_creates_notice_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("NOTICE");
        write(&sample_lock(), &path).unwrap();
        let contents = fs::read_to_string(&path).unwrap();
        assert!(contents.contains("PDFium"));
    }
}
