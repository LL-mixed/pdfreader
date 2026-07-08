package com.pdfreader

import android.os.Bundle
import androidx.activity.enableEdgeToEdge

class MainActivity : TauriActivity() {
  companion object {
    init {
      // Pre-load the bundled PDFium native library so Rust's pdfium-render can
      // bind to it via dlopen("libpdfium.so"). The .so is staged into the APK's
      // jniLibs/arm64-v8a/ by `cargo xtask build --target android`; loading it
      // here (class init, before onCreate) guarantees it is mapped into the
      // process before any PDF command reaches bind_platform().
      System.loadLibrary("pdfium")
    }
  }

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
  }
}
