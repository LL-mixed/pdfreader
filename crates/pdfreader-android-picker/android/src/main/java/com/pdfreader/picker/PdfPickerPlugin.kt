package com.pdfreader.picker

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.provider.OpenableColumns
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File
import java.io.IOException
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
      val resolver = activity.contentResolver
      val displayName = try {
        resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { cursor ->
          val column = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
          if (column >= 0 && cursor.moveToFirst()) cursor.getString(column) else null
        }
      } catch (_: Exception) {
        // Providers can expose a readable stream without file metadata.
        null
      }

      val dir = File(activity.cacheDir, "pdfreader-imports/${UUID.randomUUID()}")
      if (!dir.mkdirs()) throw IOException("Unable to create PDF import directory")
      val dest = File(dir, importFileName(displayName))
      try {
        val input = resolver.openInputStream(uri)
          ?: throw IOException("Unable to open the selected PDF")
        input.use { src ->
          dest.outputStream().use { out -> src.copyTo(out) }
        }
      } catch (ex: Exception) {
        dest.delete()
        dir.delete()
        throw ex
      }
      return dest.absolutePath
    }

    private fun importFileName(displayName: String?): String {
      val name = displayName.orEmpty().map { char ->
        if (char == '/' || char == '\\' || char.isISOControl()) '_' else char
      }.joinToString("").trim()
      if (name.isEmpty() || name == "." || name == "..") return "document.pdf"
      if (name.toByteArray(Charsets.UTF_8).size <= 255) return name
      // 60 complete code points leave space for the extension in a 255-byte component.
      return name.substring(0, name.offsetByCodePoints(0, 60)) + ".pdf"
    }
  }
}
