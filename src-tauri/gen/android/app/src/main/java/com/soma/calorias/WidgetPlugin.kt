package com.soma.calorias

import android.app.Activity
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.Plugin

/**
 * Tauri bridge for the home-screen widget. The observer installed here makes
 * Rust writes to `soma-widget.json` in the app data directory refresh every
 * widget instance immediately without blocking the command that wrote the file.
 */
@TauriPlugin
class WidgetPlugin(private val activity: Activity) : Plugin(activity) {
    init {
        try {
            WidgetProvider.ensureObserver(activity.applicationContext)
        } catch (_: Exception) {
        }
    }

    @Command
    fun refreshWidget(invoke: Invoke) {
        try {
            WidgetProvider.updateAll(activity.applicationContext)
            invoke.resolve()
        } catch (_: Exception) {
            invoke.reject("No pude actualizar el widget.")
        }
    }
}
