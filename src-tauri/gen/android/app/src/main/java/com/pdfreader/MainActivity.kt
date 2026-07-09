package com.pdfreader

import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Environment
import android.provider.Settings
import android.widget.Toast
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import com.google.android.material.dialog.MaterialAlertDialogBuilder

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
