package com.pdfreader

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Environment
import android.provider.Settings
import android.widget.Toast
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.ActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import com.google.android.material.dialog.MaterialAlertDialogBuilder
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
        Activity.RESULT_CANCELED -> invoke.reject("cancelled")
        else -> invoke.reject("Picker failed (code ${result.resultCode})")
      }
    }

  // registerForActivityResult must be called before STARTED (i.e. during or
  // before onCreate), so the launcher is created as a property initialized at
  // construction. It receives the result of the "All files access" Settings
  // page: the user toggles the switch and returns, then we re-check and toast.
  private val allFilesAccessLauncher =
    registerForActivityResult(ActivityResultContracts.StartActivityForResult()) {
      if (hasAllFilesAccess()) {
        Toast.makeText(this, "已获得存储访问权限", Toast.LENGTH_SHORT).show()
      } else {
        Toast.makeText(
            this,
            "未授权存储访问，无法打开外部 PDF 文件",
            Toast.LENGTH_LONG,
          )
          .show()
      }
    }

  /** [PdfPickerHost]: launch the SAF picker, resolving `invoke` with the path. */
  override fun requestPdfPicker(invoke: Invoke, intent: Intent) {
    pendingPickInvoke = invoke
    try {
      pdfPickerLauncher.launch(intent)
    } catch (ex: Exception) {
      pendingPickInvoke = null
      invoke.reject("Unable to launch file picker: ${ex.message}")
    }
  }

  /** True when the app holds the "All files access" special permission
   *  (MANAGE_EXTERNAL_STORAGE). On API < R the concept does not exist and
   *  legacy READ_EXTERNAL_STORAGE semantics apply, so we treat it as granted. */
  private fun hasAllFilesAccess(): Boolean =
    Build.VERSION.SDK_INT < Build.VERSION_CODES.R ||
      Environment.isExternalStorageManager()

  /** Prompt the user (once per session, when permission is missing) to grant
   *  "All files access" so PDFs under /sdcard/Download/ can be opened by path.
   *  MANAGE_EXTERNAL_STORAGE cannot be granted via a runtime dialog; the user
   *  must toggle it on the system Settings page. */
  private fun ensureStoragePermission() {
    if (hasAllFilesAccess()) return
    MaterialAlertDialogBuilder(this)
      .setTitle("需要存储访问权限")
      .setMessage(
        "打开外部存储（如 Download 目录）中的 PDF 文件需要「所有文件访问」权限。\n\n" +
          "点击「去授权」将跳转到系统设置，请开启对应开关后返回。",
      )
      .setPositiveButton("去授权") { _, _ ->
        val intent =
          Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION).apply {
            data = Uri.parse("package:$packageName")
          }
        allFilesAccessLauncher.launch(intent)
      }
      .setNegativeButton("稍后", null)
      .setCancelable(false)
      .show()
  }

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    ensureStoragePermission()
  }
}
