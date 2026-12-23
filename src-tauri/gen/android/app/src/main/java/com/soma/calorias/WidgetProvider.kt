package com.soma.calorias

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.os.Build
import android.os.Bundle
import android.os.FileObserver
import android.os.Handler
import android.os.Looper
import android.util.SizeF
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.widget.RemoteViews
import androidx.annotation.RequiresApi
import org.json.JSONObject
import java.io.File
import java.text.SimpleDateFormat
import java.util.Calendar
import java.util.Locale
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.roundToInt
import kotlin.math.roundToLong

/** Layout variant chosen by [WidgetLayoutPlanner]. */
enum class WidgetVariant {
    COMPACT,
    TALL,
    WIDE,
    FULL,
    FULL_BAR,
}

/** Result of the single pure layout decision. */
data class WidgetPlan(
    val variant: WidgetVariant,
    val showLabel: Boolean,
    val showSubtitle: Boolean,
    val showAdd: Boolean,
    val showUnit: Boolean,
    val showBar: Boolean,
    val balanceTextSizeSp: Float,
    val estimatedWidthDp: Float,
    val estimatedHeightDp: Float,
)

/**
 * One pure decision from (width dp, height dp, font scale, text lengths) to a
 * variant and text size. No Android types are used so it can be unit-tested on
 * the JVM. Layout paddings and font metrics below mirror the widget_*.xml files.
 */
object WidgetLayoutPlanner {
    const val FALLBACK_WIDTH_DP = 250f
    const val FALLBACK_HEIGHT_DP = 110f

    // Real launchers give two columns up to about 190dp and two rows up to
    // about 222dp, well over the documented cell minimums.
    private const val WIDE_THRESHOLD_DP = 200f
    private const val TALL_THRESHOLD_DP = 80f
    private const val FULL_BAR_THRESHOLD_DP = 230f

    private const val BALANCE_CHAR_WIDTH_EM = 0.58f
    private const val TEXT_CHAR_WIDTH_EM = 0.54f
    private const val SUBTITLE_CHAR_WIDTH_EM = 0.46f
    private const val BALANCE_LINE_HEIGHT = 1.18f
    private const val TEXT_LINE_HEIGHT = 1.30f
    private const val UNIT_TEXT_LENGTH = 4
    private const val UNIT_TEXT_SP = 14f
    private const val UNIT_MARGIN_DP = 5f
    private const val LABEL_TEXT_SP = 13f
    private const val SUBTITLE_TEXT_SP = 12f
    private const val FULL_LABEL_LENGTH = 13 // "Te quedan hoy"
    private const val SHORT_LABEL_LENGTH = 9 // "Te quedan"
    private const val ADD_SIZE_DP = 48f
    private const val ADD_MARGIN_DP = 8f
    private const val FULL_ADD_MARGIN_DP = 10f
    private const val MIN_READABLE_SP = 12f
    private const val MIN_SP = 1f

    fun plan(
        widthDp: Float,
        heightDp: Float,
        fontScale: Float,
        balanceTextLength: Int,
        subtitleTextLength: Int,
    ): WidgetPlan {
        val width = if (widthDp.isFinite() && widthDp > 0f) widthDp else FALLBACK_WIDTH_DP
        val height = if (heightDp.isFinite() && heightDp > 0f) heightDp else FALLBACK_HEIGHT_DP
        val scale = if (fontScale.isFinite() && fontScale > 0f) fontScale.coerceIn(0.5f, 4f) else 1f
        val balanceLength = balanceTextLength.coerceAtLeast(1)
        val subtitleLength = subtitleTextLength.coerceAtLeast(0)

        val wide = width >= WIDE_THRESHOLD_DP
        val tall = height >= TALL_THRESHOLD_DP
        val variant = when {
            wide && tall && height >= FULL_BAR_THRESHOLD_DP -> WidgetVariant.FULL_BAR
            wide && tall -> WidgetVariant.FULL
            wide -> WidgetVariant.WIDE
            tall -> WidgetVariant.TALL
            else -> WidgetVariant.COMPACT
        }

        var flags = InitialFlags(
            showLabel = variant != WidgetVariant.COMPACT,
            showSubtitle = variant == WidgetVariant.FULL || variant == WidgetVariant.FULL_BAR,
            showAdd = variant != WidgetVariant.COMPACT,
            showUnit = true,
            showBar = variant == WidgetVariant.FULL_BAR,
        )
        var textSizeSp = baseTextSizeSp(variant, balanceLength)

        var guard = 0
        while (!fits(variant, flags, textSizeSp, scale, balanceLength, subtitleLength, width, height) && guard < 500) {
            guard++
            when {
                flags.showSubtitle -> flags = flags.copy(showSubtitle = false)
                flags.showLabel -> flags = flags.copy(showLabel = false)
                flags.showAdd -> flags = flags.copy(showAdd = false)
                textSizeSp > MIN_READABLE_SP -> textSizeSp = max(MIN_READABLE_SP, textSizeSp - 0.5f)
                flags.showUnit -> flags = flags.copy(showUnit = false)
                textSizeSp > MIN_SP -> textSizeSp = max(MIN_SP, textSizeSp - 0.25f)
                else -> break
            }
        }

        val (estimatedWidth, estimatedHeight) =
            measure(variant, flags, textSizeSp, scale, balanceLength, subtitleLength)
        return WidgetPlan(
            variant = variant,
            showLabel = flags.showLabel,
            showSubtitle = flags.showSubtitle,
            showAdd = flags.showAdd,
            showUnit = flags.showUnit,
            showBar = flags.showBar,
            balanceTextSizeSp = textSizeSp,
            estimatedWidthDp = estimatedWidth,
            estimatedHeightDp = estimatedHeight,
        )
    }

    internal data class InitialFlags(
        val showLabel: Boolean,
        val showSubtitle: Boolean,
        val showAdd: Boolean,
        val showUnit: Boolean,
        val showBar: Boolean,
    )

    private fun baseTextSizeSp(variant: WidgetVariant, balanceLength: Int): Float {
        return when (variant) {
            WidgetVariant.COMPACT,
            WidgetVariant.WIDE,
            -> when {
                balanceLength <= 4 -> 28f
                balanceLength <= 7 -> 24f
                else -> 20f
            }
            WidgetVariant.TALL,
            WidgetVariant.FULL,
            -> when {
                balanceLength <= 4 -> 40f
                balanceLength <= 7 -> 32f
                else -> 24f
            }
            WidgetVariant.FULL_BAR -> when {
                balanceLength <= 4 -> 56f
                balanceLength <= 7 -> 44f
                else -> 32f
            }
        }
    }

    private fun fits(
        variant: WidgetVariant,
        flags: InitialFlags,
        textSizeSp: Float,
        fontScale: Float,
        balanceLength: Int,
        subtitleLength: Int,
        width: Float,
        height: Float,
    ): Boolean {
        val (estimatedWidth, estimatedHeight) =
            measure(variant, flags, textSizeSp, fontScale, balanceLength, subtitleLength)
        return estimatedWidth <= width + 0.01f && estimatedHeight <= height + 0.01f
    }

    internal fun measure(
        variant: WidgetVariant,
        flags: InitialFlags,
        textSizeSp: Float,
        fontScale: Float,
        balanceLength: Int,
        subtitleLength: Int,
    ): Pair<Float, Float> {
        val balanceHeight = textSizeSp * fontScale * BALANCE_LINE_HEIGHT
        val balanceWidth = balanceLength * BALANCE_CHAR_WIDTH_EM * textSizeSp * fontScale
        val unitWidth = UNIT_TEXT_LENGTH * TEXT_CHAR_WIDTH_EM * UNIT_TEXT_SP * fontScale
        val unitHeight = UNIT_TEXT_SP * fontScale * TEXT_LINE_HEIGHT
        val balanceRowWidth =
            balanceWidth + if (flags.showUnit) UNIT_MARGIN_DP + unitWidth else 0f
        val balanceRowHeight = max(balanceHeight, if (flags.showUnit) unitHeight else 0f)

        val labelLength =
            if (variant == WidgetVariant.FULL || variant == WidgetVariant.FULL_BAR) {
                FULL_LABEL_LENGTH
            } else {
                SHORT_LABEL_LENGTH
            }
        val labelWidth = labelLength * TEXT_CHAR_WIDTH_EM * LABEL_TEXT_SP * fontScale
        val labelHeight = LABEL_TEXT_SP * fontScale * TEXT_LINE_HEIGHT
        val subtitleWidth = subtitleLength * SUBTITLE_CHAR_WIDTH_EM * SUBTITLE_TEXT_SP * fontScale
        val subtitleHeight = SUBTITLE_TEXT_SP * fontScale * TEXT_LINE_HEIGHT

        return when (variant) {
            WidgetVariant.COMPACT -> {
                val width = 24f + balanceRowWidth
                val height = 12f + balanceRowHeight
                width to height
            }
            WidgetVariant.TALL -> {
                val topRowHeight = max(
                    if (flags.showAdd) ADD_SIZE_DP else 0f,
                    if (flags.showLabel) labelHeight else 0f,
                )
                val topRowWidth =
                    (if (flags.showAdd) ADD_MARGIN_DP + ADD_SIZE_DP else 0f) +
                        (if (flags.showLabel) labelWidth else 0f)
                val width = 20f + max(balanceRowWidth, topRowWidth)
                val height = 16f +
                    topRowHeight +
                    (if (topRowHeight > 0f) 2f else 0f) +
                    balanceRowHeight
                width to height
            }
            WidgetVariant.WIDE -> {
                val width = 24f +
                    balanceRowWidth +
                    (if (flags.showLabel) ADD_MARGIN_DP + labelWidth else 0f) +
                    (if (flags.showAdd) ADD_MARGIN_DP + ADD_SIZE_DP else 0f)
                val height = 8f + max(
                    balanceRowHeight,
                    max(
                        if (flags.showLabel) labelHeight else 0f,
                        if (flags.showAdd) ADD_SIZE_DP else 0f,
                    ),
                )
                width to height
            }
            WidgetVariant.FULL,
            WidgetVariant.FULL_BAR,
            -> {
                val labelRowWidth =
                    if (flags.showLabel) 18f + 6f + labelWidth else 0f
                val labelRowHeight =
                    if (flags.showLabel) max(18f, labelHeight) else 0f
                val leftWidth = max(
                    balanceRowWidth,
                    max(labelRowWidth, if (flags.showSubtitle) subtitleWidth else 0f),
                )
                val width = 30f +
                    leftWidth +
                    (if (flags.showAdd) FULL_ADD_MARGIN_DP + ADD_SIZE_DP else 0f)
                val barHeight =
                    if (variant == WidgetVariant.FULL_BAR && flags.showBar) 6f + 4f else 0f
                val height = 24f +
                    labelRowHeight +
                    2f +
                    balanceRowHeight +
                    (if (flags.showSubtitle) 3f + subtitleHeight else 0f) +
                    barHeight
                width to height
            }
        }
    }
}

/**
 * Native home-screen balance widget, resizable down to 2x1 and adapting its
 * content to the size it currently occupies.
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
            updateWidget(appContext, appWidgetManager, appWidgetId)
        }
    }

    override fun onAppWidgetOptionsChanged(
        context: Context,
        appWidgetManager: AppWidgetManager,
        appWidgetId: Int,
        newOptions: Bundle,
    ) {
        val appContext = context.applicationContext
        try {
            ensureObserver(appContext)
        } catch (_: Exception) {
        }
        updateWidget(appContext, appWidgetManager, appWidgetId)
    }

    companion object {
        const val WIDGET_FILE_NAME = "soma-widget.json"
        private const val MAX_SUMMARY_BYTES = 8192L
        private const val MAX_KCAL = 1_000_000.0
        private const val EXTRA_SHORTCUT = "soma_shortcut"
        private const val REQUEST_CODE_OPEN = 1001
        private const val REQUEST_CODE_ADD = 1002

        /** Android accepts at most 16 layouts in one size map. */
        private const val MAX_SIZE_VARIANTS = 16
        private val CANONICAL_SIZES = listOf(
            109f to 39f,
            109f to 109f,
            249f to 39f,
            249f to 109f,
            249f to 239f,
        )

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

        private fun updateWidget(context: Context, manager: AppWidgetManager, appWidgetId: Int) {
            try {
                manager.updateAppWidget(appWidgetId, viewsForWidget(context, manager, appWidgetId))
            } catch (_: Exception) {
                // A single bad update must never crash the launcher or the app.
            }
        }

        private fun viewsForWidget(
            context: Context,
            manager: AppWidgetManager,
            appWidgetId: Int,
        ): RemoteViews {
            val options = try {
                manager.getAppWidgetOptions(appWidgetId)
            } catch (_: Exception) {
                null
            }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                return buildSizeMap(context, launcherSizes(options))
            }
            val (widthDp, heightDp) = sizeFromOptions(context, options)
            return buildViewsForSize(context, widthDp, heightDp)
        }

        internal fun sizeFromOptions(context: Context, options: Bundle?): Pair<Float, Float> {
            if (options == null) {
                return WidgetLayoutPlanner.FALLBACK_WIDTH_DP to WidgetLayoutPlanner.FALLBACK_HEIGHT_DP
            }
            val minWidth = options.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH, 0).toFloat()
            val maxWidth = options.getInt(AppWidgetManager.OPTION_APPWIDGET_MAX_WIDTH, 0).toFloat()
            val minHeight = options.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_HEIGHT, 0).toFloat()
            val maxHeight = options.getInt(AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT, 0).toFloat()
            val landscape =
                context.resources.configuration.orientation == Configuration.ORIENTATION_LANDSCAPE
            val width = if (landscape) maxWidth else minWidth
            val height = if (landscape) minHeight else maxHeight
            if (!width.isFinite() || !height.isFinite() || width <= 0f || height <= 0f) {
                return WidgetLayoutPlanner.FALLBACK_WIDTH_DP to WidgetLayoutPlanner.FALLBACK_HEIGHT_DP
            }
            return width to height
        }

        /**
         * Sizes the launcher really uses for this widget (one per orientation),
         * or the canonical cell sizes when it reports none. The canonical ones
         * are 1dp under because the host picks the largest layout that fits.
         */
        @RequiresApi(Build.VERSION_CODES.S)
        internal fun launcherSizes(options: Bundle?): List<SizeF> {
            @Suppress("DEPRECATION")
            val reported = options
                ?.getParcelableArrayList<SizeF>(AppWidgetManager.OPTION_APPWIDGET_SIZES)
                .orEmpty()
                .filter { it.width > 0f && it.height > 0f }
                .distinct()
                .take(MAX_SIZE_VARIANTS)
            return reported.ifEmpty { CANONICAL_SIZES.map { (width, height) -> SizeF(width, height) } }
        }

        @RequiresApi(Build.VERSION_CODES.S)
        private fun buildSizeMap(context: Context, sizes: List<SizeF>): RemoteViews =
            RemoteViews(sizes.associateWith { buildViewsForSize(context, it.width, it.height) })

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
                updateWidget(appContext, manager, id)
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

        fun buildViewsForSize(context: Context, widthDp: Float, heightDp: Float): RemoteViews {
            val summary = readSummary(context)
            val today = currentLocalDate()
            val display = displayFor(summary, today)
            val fontScale = context.resources.configuration.fontScale.let {
                if (it.isFinite() && it > 0f) it else 1f
            }
            val plan = WidgetLayoutPlanner.plan(
                widthDp,
                heightDp,
                fontScale,
                display.balance.length,
                display.subtitle.length,
            )
            val layoutId = when (plan.variant) {
                WidgetVariant.COMPACT -> R.layout.widget_compact
                WidgetVariant.TALL -> R.layout.widget_tall
                WidgetVariant.WIDE -> R.layout.widget_wide
                WidgetVariant.FULL -> R.layout.widget_balance
                WidgetVariant.FULL_BAR -> R.layout.widget_full_bar
            }
            val views = RemoteViews(context.packageName, layoutId)
            views.setTextViewText(R.id.widget_balance, display.balance)
            views.setTextViewTextSize(
                R.id.widget_balance,
                TypedValue.COMPLEX_UNIT_SP,
                plan.balanceTextSizeSp,
            )
            views.setContentDescription(R.id.widget_root, display.contentDescription)
            views.setContentDescription(R.id.widget_balance, display.balanceDescription)
            views.setViewVisibility(
                R.id.widget_unit,
                if (plan.showUnit) View.VISIBLE else View.GONE,
            )

            when (plan.variant) {
                WidgetVariant.COMPACT -> {
                }
                WidgetVariant.TALL,
                WidgetVariant.WIDE,
                -> {
                    views.setViewVisibility(
                        R.id.widget_label,
                        if (plan.showLabel) View.VISIBLE else View.GONE,
                    )
                    views.setViewVisibility(
                        R.id.widget_add,
                        if (plan.showAdd) View.VISIBLE else View.GONE,
                    )
                }
                WidgetVariant.FULL,
                WidgetVariant.FULL_BAR,
                -> {
                    views.setViewVisibility(
                        R.id.widget_label_row,
                        if (plan.showLabel) View.VISIBLE else View.GONE,
                    )
                    views.setTextViewText(R.id.widget_subtitle, display.subtitle)
                    views.setViewVisibility(
                        R.id.widget_subtitle,
                        if (plan.showSubtitle) View.VISIBLE else View.GONE,
                    )
                    views.setViewVisibility(
                        R.id.widget_add,
                        if (plan.showAdd) View.VISIBLE else View.GONE,
                    )
                    if (plan.variant == WidgetVariant.FULL_BAR) {
                        views.setProgressBar(
                            R.id.widget_progress,
                            100,
                            progressFor(summary, today),
                            false,
                        )
                    }
                }
            }

            if (plan.variant == WidgetVariant.TALL && !plan.showLabel && !plan.showAdd) {
                // A lone figure looks better centered than anchored at the bottom.
                views.setInt(R.id.widget_balance_row, "setGravity", Gravity.CENTER_VERTICAL)
            }

            buildPendingIntent(context, add = false)?.let { pending ->
                views.setOnClickPendingIntent(R.id.widget_root, pending)
            }
            if (plan.showAdd) {
                buildPendingIntent(context, add = true)?.let { pending ->
                    views.setOnClickPendingIntent(R.id.widget_add, pending)
                }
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

        internal fun progressFor(summary: WidgetSummary?, today: String): Int {
            if (summary == null || summary.date != today) return 0
            return progressPercent(summary.goalKcal, summary.consumedKcal)
        }

        internal fun progressPercent(goalKcal: Double, consumedKcal: Double): Int {
            if (!isValidGoal(goalKcal) || consumedKcal < 0.0 || consumedKcal > MAX_KCAL) return 0
            val ratio = consumedKcal / goalKcal
            if (!ratio.isFinite()) return 0
            return (ratio.coerceIn(0.0, 1.0) * 100.0).roundToInt()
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
