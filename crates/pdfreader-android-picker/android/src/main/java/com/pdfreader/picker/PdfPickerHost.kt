package com.pdfreader.picker

import android.content.Intent
import app.tauri.plugin.Invoke

/**
 * Contract the host Activity implements so [PdfPickerPlugin] can request the
 * SAF picker without depending on the app module (which owns the generated
 * `TauriActivity` and must register the `ActivityResultLauncher` before
 * STARTED). The app's `MainActivity` implements this and forwards the launch.
 */
interface PdfPickerHost {
  /** Show the SAF picker for the given intent; resolve `invoke` with the path. */
  fun requestPdfPicker(invoke: Invoke, intent: Intent)
}
