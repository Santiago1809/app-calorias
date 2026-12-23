package com.soma.calorias

import android.appwidget.AppWidgetManager
import android.content.Context
import android.content.res.Configuration
import android.graphics.Rect
import android.os.Build
import android.os.Bundle
import android.util.SizeF
import android.util.TypedValue
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.ProgressBar
import android.widget.TextView
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import kotlin.math.roundToInt

@RunWith(AndroidJUnit4::class)
class WidgetSizeTest {
    private lateinit var base: Context
    private lateinit var summaryFile: File
    private var backup: String? = null

    private val sizes = listOf(
        110f to 40f,   // 2x1
        110f to 110f,  // 2x2 (minimum cells)
        146f to 130f,  // 2x2 realistic launcher size
        250f to 60f,   // 4x1 realistic launcher size
        250f to 40f,   // 4x1 (minimum cells)
        250f to 110f,  // 4x2
        178f to 222f,  // 2x2 on a Pixel launcher
        368f to 222f,  // 4x2 on a Pixel launcher
        250f to 240f,  // taller than 4x2
    )

    @Before
    fun setUp() {
        base = InstrumentationRegistry.getInstrumentation().targetContext
        summaryFile = File(base.applicationInfo.dataDir, WidgetProvider.WIDGET_FILE_NAME)
        backup = if (summaryFile.isFile) summaryFile.readText() else null
        val today = SimpleDateFormat("yyyy-MM-dd", Locale.US).format(Date())
        summaryFile.writeText(
            "{\"date\":\"$today\",\"goal_kcal\":2000,\"consumed_kcal\":1135," +
                "\"remaining_kcal\":865,\"updated_at_unix\":${System.currentTimeMillis() / 1000}}",
        )
    }

    @After
    fun tearDown() {
        val saved = backup
        if (saved == null) {
            summaryFile.delete()
        } else {
            summaryFile.writeText(saved)
        }
    }

    private fun scaledContext(fontScale: Float): Context {
        val config = Configuration(base.resources.configuration)
        config.fontScale = fontScale
        val context = base.createConfigurationContext(config)
        context.resources.displayMetrics.scaledDensity =
            context.resources.displayMetrics.density * fontScale
        return context
    }

    private fun dpToPx(context: Context, dp: Float): Int =
        (dp * context.resources.displayMetrics.density).roundToInt()

    private fun ancestorsExcluded(a: View, b: View): Boolean {
        var current: View? = a
        while (current != null) {
            if (current === b) return true
            current = current.parent as? View
        }
        var other: View? = b
        while (other != null) {
            if (other === a) return true
            other = other.parent as? View
        }
        return false
    }

    private fun rectRelativeTo(root: View, view: View): Rect {
        val rect = Rect(0, 0, view.width, view.height)
        var x = 0
        var y = 0
        var current: View? = view
        while (current != null && current !== root) {
            x += current.left
            y += current.top
            current = current.parent as? View
        }
        rect.offset(x, y)
        return rect
    }

    private fun collectLeaves(view: View, out: MutableList<View>) {
        if (view.visibility != View.VISIBLE) return
        if (view is ViewGroup) {
            for (index in 0 until view.childCount) {
                collectLeaves(view.getChildAt(index), out)
            }
        } else if (view is TextView || view is ImageView || view is ProgressBar) {
            out.add(view)
        }
    }

    private fun assertCleanLayout(context: Context, root: View, widthDp: Float, heightDp: Float, label: String) {
        val leaves = mutableListOf<View>()
        collectLeaves(root, leaves)
        assertTrue("$label: no content views", leaves.isNotEmpty())

        for (leaf in leaves) {
            val rect = rectRelativeTo(root, leaf)
            assertTrue("$label: leaf left cut $rect", rect.left >= -1)
            assertTrue("$label: leaf top cut $rect", rect.top >= -1)
            assertTrue("$label: leaf right cut $rect root=${root.width}", rect.right <= root.width + 1)
            assertTrue("$label: leaf bottom cut $rect root=${root.height}", rect.bottom <= root.height + 1)
            if (leaf is TextView) {
                val text = leaf.text?.toString() ?: ""
                if (text.isNotEmpty()) {
                    val layout = leaf.layout
                    assertNotNull("$label: text not laid out '$text'", layout)
                    val availableWidth = leaf.width - leaf.paddingLeft - leaf.paddingRight
                    assertTrue(
                        "$label: text wider than view '$text' layout=${layout!!.width} available=$availableWidth",
                        layout.width <= availableWidth + 1,
                    )
                    val availableHeight = leaf.height - leaf.paddingTop - leaf.paddingBottom
                    assertTrue(
                        "$label: text taller than view '$text' layout=${layout.height} available=$availableHeight",
                        layout.height <= availableHeight + 1,
                    )
                    if (layout.lineCount > 0) {
                        assertEquals("$label: ellipsized '$text'", 0, layout.getEllipsisCount(0))
                    }
                }
            }
        }

        for (i in leaves.indices) {
            for (j in i + 1 until leaves.size) {
                val a = leaves[i]
                val b = leaves[j]
                if (ancestorsExcluded(a, b)) continue
                val ra = rectRelativeTo(root, a)
                val rb = rectRelativeTo(root, b)
                val overlap = ra.intersect(rb)
                assertFalse(
                    "$label: overlap between ${a.javaClass.simpleName} and ${b.javaClass.simpleName}: $ra / $rb",
                    overlap,
                )
            }
        }

        val add = root.findViewById<View>(R.id.widget_add)
        if (add != null && add.visibility == View.VISIBLE) {
            val minPx = TypedValue.applyDimension(
                TypedValue.COMPLEX_UNIT_DIP,
                48f,
                context.resources.displayMetrics,
            )
            assertTrue("$label: + width ${add.width} < $minPx", add.width >= minPx - 1f)
            assertTrue("$label: + height ${add.height} < $minPx", add.height >= minPx - 1f)
            assertTrue("$label: + missing click listener", add.hasOnClickListeners())
        }
        assertTrue("$label: root missing click listener", root.hasOnClickListeners())
    }

    @Test
    fun realLauncherSizesAreUsedInsteadOfTheCanonicalOnes() {
        assumeTrue(Build.VERSION.SDK_INT >= Build.VERSION_CODES.S)
        val portrait = SizeF(250f, 60f)
        val landscape = SizeF(310f, 48f)
        val options = Bundle().apply {
            putParcelableArrayList(
                AppWidgetManager.OPTION_APPWIDGET_SIZES,
                arrayListOf(portrait, landscape, portrait, SizeF(0f, 0f)),
            )
        }
        assertEquals(listOf(portrait, landscape), WidgetProvider.launcherSizes(options))
        assertEquals(5, WidgetProvider.launcherSizes(null).size)
        assertEquals(5, WidgetProvider.launcherSizes(Bundle()).size)

        val many = ArrayList((1..30).map { SizeF(100f + it, 100f) })
        val manyOptions = Bundle().apply {
            putParcelableArrayList(AppWidgetManager.OPTION_APPWIDGET_SIZES, many)
        }
        assertEquals(16, WidgetProvider.launcherSizes(manyOptions).size)
    }

    @Test
    fun labelAndAddButtonShowAtRealTwoByTwoAndFourByOneSizes() {
        val context = scaledContext(1f)
        for ((widthDp, heightDp) in listOf(146f to 130f, 178f to 222f, 250f to 60f)) {
            val root = WidgetProvider.buildViewsForSize(context, widthDp, heightDp)
                .apply(context, FrameLayout(context))
            for (id in listOf(R.id.widget_label, R.id.widget_add)) {
                assertEquals(
                    "${widthDp}x$heightDp",
                    View.VISIBLE,
                    root.findViewById<View>(id).visibility,
                )
            }
        }
    }

    @Test
    fun mainSizesLayOutCleanlyAtNormalAndLargeFontScale() {
        val expectedRootDescription =
            "Te quedan 865 kilocalorías hoy. Llevas 1.135 de 2.000 kilocalorías."
        val expectedBalanceDescription = "Te quedan 865 kilocalorías hoy"
        val seenRootDescriptions = mutableSetOf<CharSequence?>()
        val seenBalanceDescriptions = mutableSetOf<CharSequence?>()

        for (fontScale in listOf(1.0f, 2.0f)) {
            val context = scaledContext(fontScale)
            for ((widthDp, heightDp) in sizes) {
                val widthPx = dpToPx(context, widthDp)
                val heightPx = dpToPx(context, heightDp)
                val container = FrameLayout(context)
                val remoteViews = WidgetProvider.buildViewsForSize(context, widthDp, heightDp)
                val inflated = remoteViews.apply(context, container)
                container.addView(inflated)
                container.measure(
                    View.MeasureSpec.makeMeasureSpec(widthPx, View.MeasureSpec.EXACTLY),
                    View.MeasureSpec.makeMeasureSpec(heightPx, View.MeasureSpec.EXACTLY),
                )
                container.layout(0, 0, widthPx, heightPx)

                val root = container.findViewById<View>(R.id.widget_root)
                assertNotNull("missing root for ${widthDp}x$heightDp fs=$fontScale", root)
                assertEquals(widthPx, root.width)
                assertEquals(heightPx, root.height)

                val label = "${widthDp}x$heightDp fs=$fontScale"
                assertCleanLayout(context, root, widthDp, heightDp, label)

                seenRootDescriptions.add(inflated.contentDescription)
                val balance = container.findViewById<TextView>(R.id.widget_balance)
                assertNotNull("missing balance for $label", balance)
                seenBalanceDescriptions.add(balance.contentDescription)

                val add = container.findViewById<View>(R.id.widget_add)
                if (add != null && add.visibility == View.VISIBLE) {
                    assertEquals(
                        "add description for $label",
                        base.getString(R.string.widget_add_content_description),
                        add.contentDescription,
                    )
                }
            }
        }

        assertEquals(setOf<CharSequence?>(expectedRootDescription), seenRootDescriptions)
        assertEquals(setOf<CharSequence?>(expectedBalanceDescription), seenBalanceDescriptions)
        assertTrue(
            "expected clickable variants with +",
            sizes.any { it.first >= 146f },
        )
    }
}
