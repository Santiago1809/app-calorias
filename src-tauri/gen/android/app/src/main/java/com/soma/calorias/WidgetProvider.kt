package com.soma.calorias

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.os.FileObserver
import android.os.Handler
import android.os.Looper
import android.util.TypedValue
import android.widget.RemoteViews
import org.json.JSONObject
import java.io.File
import java.text.SimpleDateFormat
import java.util.Calendar
import java.util.Locale
import kotlin.math.abs
import kotlin.math.roundToLong

/**
 * Native 4x2 home-screen balance widget.
 *
 * Reads `soma-widget.json` from the app data directory root (where Rust's
 * `app_data_dir()` writes it atomically) on every update, falling back to
 * `filesDir/soma-widget.json` for older installs, and refreshes itself when a
 * new summary lands via a [FileObserver] watching that data directory.
 */
class WidgetProvider : AppWidgetProvider() {

    override fun onUpdate(context: Context, appWidgetManager: AppWidgetManager, appWidgetIds: IntArray) {
        val appContext = context.applicationContext
        try {
            ensureObserver(appContext)
        } catch (_: Exception) {
        }
        for (appWidgetId in appWidgetIds) {
            try {
                appWidgetManager.updateAppWidget(appWidgetId, buildViews(appContext))
            } catch (_: Exception) {
                // A single bad update must never crash the launcher or the app.
            }
        }
    }

    companion object {
        const val WIDGET_FILE_NAME = "soma-widget.json"
        private const val MAX_SUMMARY_BYTES = 8192L
        private const val MAX_KCAL = 1_000_000.0
        private const val EXTRA_SHORTCUT = "soma_shortcut"
        private const val REQUEST_CODE_OPEN = 1001
        private const val REQUEST_CODE_ADD = 1002

        private val observerLock = Any()

        @Volatile
        private var observer: FileObserver? = null

        internal data class WidgetSummary(
            val date: String,
            val goalKcal: Double,
            val consumedKcal: Double,
            val remainingKcal: Double,
        )

        internal data class WidgetDisplay(
            val balance: String,
            val subtitle: String,
            val contentDescription: String,
            val balanceDescription: String,
        )

        fun updateAll(context: Context) {
            val appContext = context.applicationContext ?: return
            val manager = AppWidgetManager.getInstance(appContext) ?: return
            val component = ComponentName(appContext, WidgetProvider::class.java)
            val ids = try {
                manager.getAppWidgetIds(component)
            } catch (_: Exception) {
                return
            }
            if (ids == null || ids.isEmpty()) return
            for (id in ids) {
                try {
                    manager.updateAppWidget(id, buildViews(appContext))
                } catch (_: Exception) {
                }
            }
        }

        @Suppress("DEPRECATION")
        fun ensureObserver(context: Context) {
            if (observer != null) return
            synchronized(observerLock) {
                if (observer != null) return
                val appContext = context.applicationContext ?: context
                val dir = summaryDir(appContext)
                val watcher = object : FileObserver(
                    dir.absolutePath,
                    FileObserver.CLOSE_WRITE or FileObserver.MOVED_TO or FileObserver.CREATE,
                ) {
                    override fun onEvent(event: Int, path: String?) {
                        if (path != WIDGET_FILE_NAME) return
                        try {
                            Handler(Looper.getMainLooper()).post {
                                try {
                                    updateAll(appContext)
                                } catch (_: Exception) {
                                }
                            }
                        } catch (_: Exception) {
                        }
                    }
                }
                try {
                    watcher.startWatching()
                    observer = watcher
                } catch (_: Exception) {
                }
            }
        }

        private fun buildViews(context: Context): RemoteViews {
            val views = RemoteViews(context.packageName, R.layout.widget_balance)
            val summary = readSummary(context)
            val display = displayFor(summary, currentLocalDate())
            views.setTextViewText(R.id.widget_balance, display.balance)
            views.setTextViewText(R.id.widget_subtitle, display.subtitle)
            views.setTextViewTextSize(
                R.id.widget_balance,
                TypedValue.COMPLEX_UNIT_SP,
                balanceTextSizeSp(display.balance),
            )
            views.setContentDescription(R.id.widget_root, display.contentDescription)
            views.setContentDescription(R.id.widget_balance, display.balanceDescription)

            buildPendingIntent(context, add = false)?.let { pending ->
                views.setOnClickPendingIntent(R.id.widget_root, pending)
            }
            buildPendingIntent(context, add = true)?.let { pending ->
                views.setOnClickPendingIntent(R.id.widget_add, pending)
            }
            return views
        }

        private fun buildPendingIntent(context: Context, add: Boolean): PendingIntent? {
            return try {
                val intent = Intent(context, MainActivity::class.java).apply {
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP)
                    if (add) putExtra(EXTRA_SHORTCUT, "add")
                }
                val flags = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
                PendingIntent.getActivity(
                    context,
                    if (add) REQUEST_CODE_ADD else REQUEST_CODE_OPEN,
                    intent,
                    flags,
                )
            } catch (_: Exception) {
                null
            }
        }

        private fun summaryDir(context: Context): File {
            return File(context.applicationInfo.dataDir)
        }

        private fun readSummary(context: Context): WidgetSummary? {
            return try {
                readSummaryFrom(
                    File(summaryDir(context), WIDGET_FILE_NAME),
                    File(context.filesDir, WIDGET_FILE_NAME),
                )
            } catch (_: Exception) {
                null
            }
        }

        /**
         * Uses [primary] whenever it exists, even if it is corrupt or oversized
         * (which yields null instead of falling back to a stale [fallback]).
         * [fallback] is read only when [primary] is absent.
         */
        internal fun readSummaryFrom(primary: File, fallback: File): WidgetSummary? {
            val file = if (primary.isFile) primary else fallback
            return try {
                if (!file.isFile) return null
                val length = file.length()
                if (length <= 0L || length > MAX_SUMMARY_BYTES) return null
                parseSummary(file.readText())
            } catch (_: Exception) {
                null
            }
        }

        internal fun parseSummary(raw: String): WidgetSummary? {
            return try {
                val obj = JSONObject(raw)
                val date = stringOrNull(obj, "date") ?: return null
                if (!isValidDate(date)) return null
                val goal = numberOrNull(obj, "goal_kcal") ?: return null
                val consumed = numberOrNull(obj, "consumed_kcal") ?: return null
                val remaining = numberOrNull(obj, "remaining_kcal") ?: return null
                val updated = numberOrNull(obj, "updated_at_unix") ?: return null
                if (updated < 0.0) return null
                if (!isValidGoal(goal)) return null
                if (consumed < 0.0 || consumed > MAX_KCAL) return null
                if (abs(remaining) > MAX_KCAL) return null
                WidgetSummary(date, goal, consumed, remaining)
            } catch (_: Exception) {
                null
            }
        }

        private fun numberOrNull(obj: JSONObject, key: String): Double? {
            if (!obj.has(key) || obj.isNull(key)) return null
            val raw = obj.opt(key)
            if (raw !is Number) return null
            val value = raw.toDouble()
            if (!value.isFinite()) return null
            return value
        }

        private fun stringOrNull(obj: JSONObject, key: String): String? {
            if (!obj.has(key) || obj.isNull(key)) return null
            val raw = obj.opt(key)
            return raw as? String
        }

        private fun isValidDate(value: String): Boolean {
            if (!Regex("^\\d{4}-\\d{2}-\\d{2}$").matches(value)) return false
            return try {
                val format = SimpleDateFormat("yyyy-MM-dd", Locale.US)
                format.isLenient = false
                val parsed = format.parse(value) ?: return false
                format.format(parsed) == value
            } catch (_: Exception) {
                false
            }
        }

        internal fun displayFor(summary: WidgetSummary?, today: String): WidgetDisplay {
            if (summary == null) return fallbackDisplay()
            if (summary.date != today) {
                if (!isValidGoal(summary.goalKcal)) return fallbackDisplay()
                val goal = formatKcal(summary.goalKcal)
                val goalUnit = kcalUnit(summary.goalKcal)
                return WidgetDisplay(
                    balance = goal,
                    subtitle = "Llevas 0 de $goal kcal",
                    contentDescription = "Te quedan $goal $goalUnit hoy. Llevas 0 de $goal $goalUnit.",
                    balanceDescription = "Te quedan $goal $goalUnit hoy",
                )
            }
            if (!isValidGoal(summary.goalKcal) ||
                summary.consumedKcal < 0.0 || summary.consumedKcal > MAX_KCAL ||
                abs(summary.remainingKcal) > MAX_KCAL
            ) {
                return fallbackDisplay()
            }
            val goal = formatKcal(summary.goalKcal)
            val consumed = formatKcal(summary.consumedKcal)
            val remaining = formatKcal(summary.remainingKcal)
            val remainingUnit = kcalUnit(summary.remainingKcal)
            val goalUnit = kcalUnit(summary.goalKcal)
            return WidgetDisplay(
                balance = remaining,
                subtitle = "Llevas $consumed de $goal kcal",
                contentDescription = "Te quedan $remaining $remainingUnit hoy. Llevas $consumed de $goal $goalUnit.",
                balanceDescription = "Te quedan $remaining $remainingUnit hoy",
            )
        }

        private fun isValidGoal(value: Double): Boolean {
            return value.isFinite() && value > 0.0 && value <= MAX_KCAL
        }

        private fun fallbackDisplay(): WidgetDisplay {
            return WidgetDisplay(
                balance = "—",
                subtitle = "Abre sôma",
                contentDescription = "Abre sôma para ver tu saldo de calorías.",
                balanceDescription = "Abre sôma para ver tu saldo de calorías.",
            )
        }

        private fun kcalUnit(value: Double): String {
            val rounded = value.roundToLong()
            return if (rounded == 1L || rounded == -1L) "kilocaloría" else "kilocalorías"
        }

        internal fun formatKcal(value: Double): String {
            if (!value.isFinite() || abs(value) > 1_000_000_000.0) return "—"
            val rounded = value.roundToLong()
            val negative = rounded < 0L
            val digits = abs(rounded).toString()
            val out = StringBuilder(digits.length + 3)
            for (index in digits.indices) {
                if (index > 0 && (digits.length - index) % 3 == 0) out.append('.')
                out.append(digits[index])
            }
            return if (negative) "−$out" else out.toString()
        }

        private fun balanceTextSizeSp(balance: String): Float {
            return when {
                balance.length <= 4 -> 40f
                balance.length <= 7 -> 32f
                else -> 24f
            }
        }

        private fun currentLocalDate(): String {
            return try {
                val calendar = Calendar.getInstance()
                val format = SimpleDateFormat("yyyy-MM-dd", Locale.US)
                format.format(calendar.time)
            } catch (_: Exception) {
                ""
            }
        }
    }
}
