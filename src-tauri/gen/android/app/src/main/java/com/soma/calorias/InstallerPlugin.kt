package com.soma.calorias

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.core.content.FileProvider
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File

// The only non-release pages the app may open; compared exactly, never by prefix.
private const val PRIVACY_POLICY_URL = "https://aioniq-soma.vercel.app/privacidad"
private const val AI_STUDIO_URL = "https://aistudio.google.com/apikey"

@TauriPlugin
class InstallerPlugin(private val activity: Activity) : Plugin(activity) {
  private fun resolveNeedsPermission(invoke: Invoke, needsPermission: Boolean) {
    val result = JSObject()
    result.put("needsPermission", needsPermission)
    invoke.resolve(result)
  }

  @Command
  fun installApk(invoke: Invoke) {
    try {
      val rawPath = invoke.getArgs().getString("path")
      if (rawPath.isBlank()) {
        invoke.reject("Ruta de actualización inválida.")
        return
      }
      val cacheRoot = activity.cacheDir.canonicalFile
      val file = File(rawPath).canonicalFile
      val insideCache = file.path.startsWith(cacheRoot.path + File.separator)
      if (!insideCache || !file.isFile || !file.name.endsWith(".apk")) {
        invoke.reject("La ruta de actualización no es válida.")
        return
      }

      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O &&
        !activity.packageManager.canRequestPackageInstalls()
      ) {
        val settingsIntent = Intent(
          Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
          Uri.parse("package:${activity.packageName}"),
        ).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        activity.startActivity(settingsIntent)
        resolveNeedsPermission(invoke, true)
        return
      }

      val uri = FileProvider.getUriForFile(
        activity,
        "${activity.packageName}.fileprovider",
        file,
      )
      val installIntent = Intent(Intent.ACTION_VIEW)
        .setDataAndType(uri, "application/vnd.android.package-archive")
        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
      activity.startActivity(installIntent)
      resolveNeedsPermission(invoke, false)
    } catch (e: Exception) {
      invoke.reject("No pude abrir el instalador de Android. Intenta abrir el enlace en el navegador.")
    }
  }

  @Command
  fun openUrl(invoke: Invoke) {
    try {
      val rawUrl = invoke.getArgs().getString("url")
      val uri = Uri.parse(rawUrl)
      val path = uri.path ?: ""
      val isRelease = uri.scheme == "https" &&
        uri.host == "github.com" &&
        path.startsWith("/Santiago1809/app-calorias/releases/")
      if (!isRelease && rawUrl != PRIVACY_POLICY_URL && rawUrl != AI_STUDIO_URL) {
        invoke.reject("El enlace no es válido.")
        return
      }
      val intent = Intent(Intent.ACTION_VIEW, uri)
        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
      activity.startActivity(intent)
      invoke.resolve()
    } catch (e: Exception) {
      invoke.reject("No pude abrir el navegador.")
    }
  }
}
