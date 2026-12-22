package com.soma.calorias

import android.app.Activity
import android.content.ClipData
import android.content.ContentValues
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import android.util.Base64
import androidx.core.content.FileProvider
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.Plugin
import java.io.File

/**
 * S26: save a meal photo to the gallery (MediaStore, Android 10+, no storage
 * permission) and share it with ACTION_SEND through a dedicated FileProvider
 * whose only shared path is the cache subfolder `shared_photos/`.
 */
@TauriPlugin
class PhotoPlugin(private val activity: Activity) : Plugin(activity) {
  private val maxBytes = 24 * 1024 * 1024

  private fun decodeJpeg(invoke: Invoke): ByteArray? {
    val raw = try {
      invoke.getArgs().optString("dataBase64", "")
    } catch (_: Exception) {
      ""
    }
    if (raw.isEmpty() || raw.length > 34 * 1024 * 1024) {
      invoke.reject("La foto no es válida.")
      return null
    }
    val bytes = try {
      Base64.decode(raw, Base64.DEFAULT)
    } catch (_: IllegalArgumentException) {
      invoke.reject("La foto está dañada.")
      return null
    }
    if (bytes.size < 3 || bytes.size > maxBytes ||
      bytes[0] != 0xFF.toByte() || bytes[1] != 0xD8.toByte() || bytes[2] != 0xFF.toByte()
    ) {
      invoke.reject("La foto guardada no es un JPEG válido.")
      return null
    }
    return bytes
  }

  @Command
  fun savePhoto(invoke: Invoke) {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
      invoke.reject("Guardar en la galería requiere Android 10 o superior.")
      return
    }
    val bytes = decodeJpeg(invoke) ?: return
    val resolver = activity.contentResolver
    val values = ContentValues().apply {
      put(MediaStore.Images.Media.DISPLAY_NAME, "soma-" + System.currentTimeMillis() + ".jpg")
      put(MediaStore.Images.Media.MIME_TYPE, "image/jpeg")
      put(MediaStore.Images.Media.RELATIVE_PATH, Environment.DIRECTORY_PICTURES + "/sôma")
      put(MediaStore.Images.Media.IS_PENDING, 1)
    }
    val collection = MediaStore.Images.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY)
    val item: Uri? = try {
      resolver.insert(collection, values)
    } catch (_: Exception) {
      null
    }
    if (item == null) {
      invoke.reject("No pude guardar la foto en la galería.")
      return
    }
    try {
      val out = resolver.openOutputStream(item)
      if (out == null) {
        throw IllegalStateException("sin salida")
      }
      out.use { it.write(bytes) }
      val done = ContentValues().apply {
        put(MediaStore.Images.Media.IS_PENDING, 0)
      }
      resolver.update(item, done, null, null)
      invoke.resolve()
    } catch (_: Exception) {
      try {
        resolver.delete(item, null, null)
      } catch (_: Exception) {
      }
      invoke.reject("No pude guardar la foto en la galería.")
    }
  }

  @Command
  fun sharePhoto(invoke: Invoke) {
    val bytes = decodeJpeg(invoke) ?: return
    var file: File? = null
    try {
      val dir = File(activity.cacheDir, "shared_photos")
      if (!dir.exists() && !dir.mkdirs()) {
        throw IllegalStateException("sin carpeta")
      }
      dir.listFiles()?.forEach { it.delete() }
      val target = File(dir, "foto-" + System.currentTimeMillis() + ".jpg")
      target.writeBytes(bytes)
      file = target
      val uri = FileProvider.getUriForFile(
        activity,
        activity.packageName + ".photo.fileprovider",
        target,
      )
      val send = Intent(Intent.ACTION_SEND).apply {
        type = "image/jpeg"
        putExtra(Intent.EXTRA_STREAM, uri)
        clipData = ClipData.newRawUri("foto", uri)
        addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
      }
      val chooser = Intent.createChooser(send, "Compartir foto")
      chooser.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
      activity.startActivity(chooser)
      invoke.resolve()
    } catch (_: Exception) {
      try {
        file?.delete()
      } catch (_: Exception) {
      }
      invoke.reject("No pude compartir la foto.")
    }
  }
}
