package com.pdfreader

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.ActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import com.pdfreader.picker.PdfPickerHost
import com.pdfreader.picker.PdfPickerPlugin

class MainActivity : TauriActivity(), PdfPickerHost {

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

  // SAF picker: the ActivityResultLauncher MUST be registered before the
  // activity reaches STARTED, so it is created as a property initialized at
  // construction (registerForActivityResult is called during construction,
  // before onCreate completes). This is why we host it here rather than in the
  // Tauri plugin — the plugin registers lazily and crashes on some Android
  // versions (tauri#15506). The pending Invoke is resolved when the user picks
  // (or cancels) a file.
  private var pendingPickInvoke: Invoke? = null
  private val pdfPickerLauncher =
    registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { result: ActivityResult ->
      val invoke = pendingPickInvoke
      pendingPickInvoke = null
      if (invoke == null) return@registerForActivityResult
      when (result.resultCode) {
        Activity.RESULT_OK -> {
          val uri: Uri? = result.data?.data
          if (uri == null) {
            invoke.reject("No file selected")
            return@registerForActivityResult
          }
          try {
            val path = PdfPickerPlugin.copyUriToFile(this, uri)
            val ret = JSObject()
            ret.put("path", path)
            invoke.resolve(ret)
          } catch (ex: Exception) {
            invoke.reject("Failed to copy picked file: ${ex.message}")
          }
        }
        Activity.RESULT_CANCELED -> invoke.resolve(JSObject())
        else -> invoke.reject("Picker failed (code ${result.resultCode})")
      }
    }

  /** [PdfPickerHost]: launch the SAF picker, resolving `invoke` with the path. */
  override fun requestPdfPicker(invoke: Invoke, intent: Intent) {
    if (pendingPickInvoke != null) {
      invoke.reject("A PDF picker is already open")
      return
    }
    pendingPickInvoke = invoke
    try {
      pdfPickerLauncher.launch(intent)
    } catch (ex: Exception) {
      pendingPickInvoke = null
      invoke.reject("Unable to launch file picker: ${ex.message}")
    }
  }

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    enterImmersiveMode()
  }

  override fun onWindowFocusChanged(hasFocus: Boolean) {
    super.onWindowFocusChanged(hasFocus)
    if (hasFocus) enterImmersiveMode()
  }

  private fun enterImmersiveMode() {
    WindowCompat.getInsetsController(window, window.decorView).apply {
      systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
      hide(WindowInsetsCompat.Type.systemBars())
    }
  }
}
