package com.pdfreader.picker

import android.app.Activity
import android.content.Intent
import android.net.Uri
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File
import java.util.UUID

@InvokeArg
class CopyUriArgs {
  lateinit var uri: String
}

/**
 * File picking + content-URI → cache-file bridging for Android.
 *
 * `pickPdf` launches the SAF (`ACTION_OPEN_DOCUMENT`) picker via the host
 * Activity (see [PdfPickerHost]) and, once the user selects a PDF, copies its
 * bytes into a persistent cache file under `cacheDir/pdfreader-imports/`,
 * returning the path. The file must outlive the open document because pdfium
 * re-reads it by path on every render.
 *
 * `copyUriToCache` does only the copy half, for callers that already hold a
 * `content://` URI.
 *
 * NOTE: `tauri-plugin-dialog`'s file picker registers its launcher lazily and
 * crashes on some Android versions ("unregistered ActivityResultLauncher",
 * tauri#15506). We avoid it by having the host Activity register the launcher
 * eagerly at creation and expose it via [PdfPickerHost].
 */
@TauriPlugin
class PdfPickerPlugin(private val activity: Activity) : Plugin(activity) {

  @Command
  fun pickPdf(invoke: Invoke) {
    val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
      addCategory(Intent.CATEGORY_OPENABLE)
      type = "application/pdf"
    }
    val host = activity as? PdfPickerHost
    if (host == null) {
      invoke.reject("host activity does not implement PdfPickerHost")
      return
    }
    host.requestPdfPicker(invoke, intent)
  }

  @Command
  fun copyUriToCache(invoke: Invoke) {
    try {
      val args = invoke.parseArgs(CopyUriArgs::class.java)
      val path = copyUriToFile(activity, Uri.parse(args.uri))
      val ret = JSObject()
      ret.put("path", path)
      invoke.resolve(ret)
    } catch (ex: Exception) {
      invoke.reject("copyUriToCache failed: ${ex.message}")
    }
  }

  companion object {
    /** Copy a content URI's bytes into a persistent cache file, returning its path. */
    fun copyUriToFile(activity: Activity, uri: Uri): String {
      val input = activity.contentResolver.openInputStream(uri)
        ?: throw java.io.IOException("Unable to open input stream for URI: $uri")
      val dir = File(activity.cacheDir, "pdfreader-imports").apply { mkdirs() }
      val dest = File(dir, "${UUID.randomUUID()}.pdf")
      input.use { src ->
        dest.outputStream().use { out -> src.copyTo(out) }
      }
      return dest.absolutePath
    }
  }
}
