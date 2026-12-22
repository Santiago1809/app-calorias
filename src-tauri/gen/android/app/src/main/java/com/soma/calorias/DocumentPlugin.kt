package com.soma.calorias

import android.app.Activity
import android.content.ClipData
import android.content.Intent
import androidx.activity.result.ActivityResult
import androidx.core.content.FileProvider
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File
import java.io.FileOutputStream

/**
 * S34: save/import backups with the system document picker (ACTION_CREATE_DOCUMENT /
 * ACTION_OPEN_DOCUMENT, no storage permission) and share through the existing
 * app FileProvider. Files are copied by streams in app-private cache; decode
 * never crosses IPC as base64. Plaintext temporary files are deleted after use.
 */
@TauriPlugin
class DocumentPlugin(private val activity: Activity) : Plugin(activity) {
  private val maxBytes = 512L * 1024L * 1024L
  private var pendingSource: File? = null

  private fun docsDir(): File {
    val dir = File(activity.cacheDir, "soma-docs")
    if (!dir.exists() && !dir.mkdirs()) {
      throw IllegalStateException("No pude preparar la carpeta temporal de la app.")
    }
    return dir.canonicalFile
  }

  private fun argString(invoke: Invoke, key: String): String {
    return try {
      invoke.getArgs().optString(key, "")
    } catch (_: Exception) {
      ""
    }
  }

  private fun safeFileName(raw: String, fallback: String): String {
    val name = raw.trim()
    if (name.isEmpty() || name.length > 120 ||
      !name.matches(Regex("^[A-Za-z0-9][A-Za-z0-9._-]*$")) ||
      name.contains("..")
    ) {
      return fallback
    }
    return name
  }

  private fun stagedSource(rawPath: String): File {
    if (rawPath.isBlank() || rawPath.length > 1024) {
      throw IllegalArgumentException("No pude preparar el archivo de la copia.")
    }
    val root = docsDir()
    val source = File(rawPath).canonicalFile
    if (!source.path.startsWith(root.path + File.separator) || !source.isFile) {
      throw IllegalArgumentException("El archivo de la copia no es válido.")
    }
    if (source.length() > maxBytes) {
      throw IllegalArgumentException("La copia es demasiado grande para compartirla.")
    }
    return source
  }

  @Command
  fun saveDocument(invoke: Invoke) {
    try {
      if (pendingSource != null) {
        invoke.reject("Ya hay una operación de archivos en curso.")
        return
      }
      val rawPath = argString(invoke, "sourcePath")
      val source = stagedSource(rawPath)
      val fileName = safeFileName(argString(invoke, "fileName"), "soma-copia.soma")
      pendingSource = source
      val intent = Intent(Intent.ACTION_CREATE_DOCUMENT).apply {
        addCategory(Intent.CATEGORY_OPENABLE)
        type = "application/octet-stream"
        putExtra(Intent.EXTRA_TITLE, fileName)
        addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION)
      }
      startActivityForResult(invoke, intent, "saveResult")
    } catch (e: Exception) {
      pendingSource = null
      invoke.reject(e.message ?: "No pude abrir el selector para guardar la copia.")
    }
  }

  @ActivityCallback
  fun saveResult(invoke: Invoke, result: ActivityResult) {
    val source = pendingSource
    pendingSource = null
    try {
      if (result.resultCode != Activity.RESULT_OK || result.data?.data == null) {
        val out = JSObject()
        out.put("cancelled", true)
        invoke.resolve(out)
        return
      }
      val uri = result.data?.data!!
      val input = source?.inputStream() ?: throw IllegalStateException("No pude leer la copia.")
      input.use { ins ->
        val output = activity.contentResolver.openOutputStream(uri)
          ?: throw IllegalStateException("No pude guardar la copia en el archivo elegido.")
        output.use { outs ->
          val buffer = ByteArray(64 * 1024)
          var total = 0L
          while (true) {
            val read = ins.read(buffer)
            if (read < 0) break
            total += read
            if (total > maxBytes) {
              throw IllegalStateException("La copia es demasiado grande.")
            }
            outs.write(buffer, 0, read)
          }
          outs.flush()
        }
      }
      val out = JSObject()
      out.put("cancelled", false)
      invoke.resolve(out)
    } catch (e: Exception) {
      invoke.reject(e.message ?: "No pude guardar la copia.")
    } finally {
      try {
        source?.delete()
      } catch (_: Exception) {
      }
    }
  }

  @Command
  fun openDocument(invoke: Invoke) {
    try {
      if (pendingSource != null) {
        invoke.reject("Ya hay una operación de archivos en curso.")
        return
      }
      val dir = docsDir()
      // Clean import leftovers from earlier interrupted sessions.
      dir.listFiles()?.forEach { f ->
        if (f.isFile && f.name.startsWith("import-") && f.name.endsWith(".soma")) {
          f.delete()
        }
      }
      val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
        addCategory(Intent.CATEGORY_OPENABLE)
        type = "*/*"
        addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
      }
      startActivityForResult(invoke, intent, "openResult")
    } catch (e: Exception) {
      invoke.reject(e.message ?: "No pude abrir el selector de archivos.")
    }
  }

  @ActivityCallback
  fun openResult(invoke: Invoke, result: ActivityResult) {
    var target: File? = null
    try {
      if (result.resultCode != Activity.RESULT_OK || result.data?.data == null) {
        val out = JSObject()
        out.put("cancelled", true)
        invoke.resolve(out)
        return
      }
      val uri = result.data?.data!!
      val dir = docsDir()
      target = File(dir, "import-" + System.nanoTime() + ".soma")
      val input = activity.contentResolver.openInputStream(uri)
        ?: throw IllegalStateException("No pude leer el archivo seleccionado.")
      input.use { ins ->
        FileOutputStream(target).use { outs ->
          val buffer = ByteArray(64 * 1024)
          var total = 0L
          while (true) {
            val read = ins.read(buffer)
            if (read < 0) break
            total += read
            if (total > maxBytes) {
              throw IllegalStateException("El archivo es demasiado grande para ser una copia de sôma.")
            }
            outs.write(buffer, 0, read)
          }
          outs.flush()
        }
      }
      if (target.length() <= 0L) {
        throw IllegalStateException("El archivo seleccionado está vacío.")
      }
      val out = JSObject()
      out.put("cancelled", false)
      out.put("path", target.absolutePath)
      target = null
      invoke.resolve(out)
    } catch (e: Exception) {
      try {
        target?.delete()
      } catch (_: Exception) {
      }
      invoke.reject(e.message ?: "No pude leer el archivo seleccionado.")
    }
  }

  @Command
  fun shareDocument(invoke: Invoke) {
    var target: File? = null
    var source: File? = null
    try {
      val rawPath = argString(invoke, "sourcePath")
      source = stagedSource(rawPath)
      val fileName = safeFileName(argString(invoke, "fileName"), "soma-copia.soma")
      val shareDir = File(activity.cacheDir, "shared_docs")
      if (!shareDir.exists() && !shareDir.mkdirs()) {
        throw IllegalStateException("No pude preparar el archivo para compartir.")
      }
      shareDir.listFiles()?.forEach { it.delete() }
      val copy = File(shareDir, fileName)
      source.inputStream().use { ins ->
        FileOutputStream(copy).use { outs ->
          val buffer = ByteArray(64 * 1024)
          var total = 0L
          while (true) {
            val read = ins.read(buffer)
            if (read < 0) break
            total += read
            if (total > maxBytes) {
              throw IllegalStateException("La copia es demasiado grande para compartirla.")
            }
            outs.write(buffer, 0, read)
          }
          outs.flush()
        }
      }
      target = copy
      val uri = FileProvider.getUriForFile(
        activity,
        activity.packageName + ".fileprovider",
        copy,
      )
      val send = Intent(Intent.ACTION_SEND).apply {
        type = "application/octet-stream"
        putExtra(Intent.EXTRA_STREAM, uri)
        putExtra(Intent.EXTRA_SUBJECT, fileName)
        clipData = ClipData.newRawUri(fileName, uri)
        addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
      }
      val chooser = Intent.createChooser(send, "Compartir copia")
      chooser.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
      activity.startActivity(chooser)
      val out = JSObject()
      out.put("cancelled", false)
      invoke.resolve(out)
    } catch (e: Exception) {
      try {
        target?.delete()
      } catch (_: Exception) {
      }
      invoke.reject(e.message ?: "No pude compartir la copia.")
    } finally {
      try {
        source?.delete()
      } catch (_: Exception) {
      }
    }
  }
}
