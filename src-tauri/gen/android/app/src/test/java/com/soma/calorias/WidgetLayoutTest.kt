package com.soma.calorias

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class WidgetLayoutTest {
    private val texts = listOf("—", "0", "1.135", "−1.234", "12.345", "−123.456")
    private val fontScales = listOf(0.85f, 1.0f, 1.15f, 1.3f, 1.5f, 1.75f, 2.0f)
    private val subtitle = "Llevas 1.135 de 2.000 kcal"

    private fun plan(width: Float, height: Float, fontScale: Float, balance: String, subtitleText: String = subtitle): WidgetPlan {
        return WidgetLayoutPlanner.plan(width, height, fontScale, balance.length, subtitleText.length)
    }

    private fun variantRank(variant: WidgetVariant): Int = when (variant) {
        WidgetVariant.COMPACT -> 0
        WidgetVariant.TALL, WidgetVariant.WIDE -> 1
        WidgetVariant.FULL -> 2
        WidgetVariant.FULL_BAR -> 3
    }

    @Test
    fun everySizeAndFontScaleAndTextFitsItsEstimate() {
        var width = 40
        while (width <= 600) {
            var height = 40
            while (height <= 600) {
                for (fontScale in fontScales) {
                    for (text in texts) {
                        val result = plan(width.toFloat(), height.toFloat(), fontScale, text)
                        assertTrue(
                            "overflow at ${width}x$height fs=$fontScale text=$text: ${result.estimatedWidthDp}x${result.estimatedHeightDp}",
                            result.estimatedWidthDp <= width + 0.01f &&
                                result.estimatedHeightDp <= height + 0.01f,
                        )
                        assertTrue(result.balanceTextSizeSp.isFinite() && result.balanceTextSizeSp >= 1f)
                    }
                }
                height += 20
            }
            width += 20
        }
    }

    @Test
    fun variantSelectionMatchesTheMainCellSizes() {
        assertEquals(WidgetVariant.COMPACT, plan(110f, 40f, 1f, "1.135").variant)
        assertEquals(WidgetVariant.TALL, plan(110f, 110f, 1f, "1.135").variant)
        assertEquals(WidgetVariant.WIDE, plan(250f, 40f, 1f, "1.135").variant)
        assertEquals(WidgetVariant.FULL, plan(250f, 110f, 1f, "1.135").variant)
        assertEquals(WidgetVariant.FULL_BAR, plan(250f, 240f, 1f, "1.135").variant)

        // Sizes measured on a Pixel launcher with a 4-column grid.
        val realTwoByTwo = plan(178f, 222f, 1f, "2.000")
        assertEquals(WidgetVariant.TALL, realTwoByTwo.variant)
        assertTrue(realTwoByTwo.showLabel && realTwoByTwo.showAdd && realTwoByTwo.showUnit)
        val realFourByTwo = plan(368f, 222f, 1f, "2.000")
        assertEquals(WidgetVariant.FULL, realFourByTwo.variant)
        assertEquals(32f, realFourByTwo.balanceTextSizeSp, 0f)
    }

    @Test
    fun fourByTwoKeepsTheOriginalTextSizesAndAllParts() {
        val expectedSizes = mapOf(
            "—" to 40f,
            "0" to 40f,
            "1.135" to 32f,
            "−1.234" to 32f,
            "12.345" to 32f,
            "−123.456" to 24f,
        )
        for ((text, expected) in expectedSizes) {
            val result = plan(250f, 110f, 1f, text)
            assertEquals("size for $text", expected, result.balanceTextSizeSp, 0.001f)
            assertEquals(WidgetVariant.FULL, result.variant)
            assertTrue("label for $text", result.showLabel)
            assertTrue("subtitle for $text", result.showSubtitle)
            assertTrue("add for $text", result.showAdd)
            assertTrue("unit for $text", result.showUnit)
            assertFalse(result.showBar)
        }
    }

    @Test
    fun secondaryPartsDisappearInTheSpecifiedOrder() {
        // Subtitle goes first, then label, then +, all before the figure.
        val subtitleHidden = plan(250f, 110f, 1.2f, "0")
        assertFalse(subtitleHidden.showSubtitle)
        assertTrue(subtitleHidden.showLabel)
        assertTrue(subtitleHidden.showAdd)
        assertTrue(subtitleHidden.showUnit)
        assertEquals(WidgetVariant.FULL, subtitleHidden.variant)

        val labelHidden = plan(250f, 110f, 1.35f, "0")
        assertFalse(labelHidden.showSubtitle)
        assertFalse(labelHidden.showLabel)
        assertTrue(labelHidden.showAdd)
        assertTrue(labelHidden.showUnit)

        val addHidden = plan(200f, 110f, 1f, "12.345")
        assertFalse(addHidden.showSubtitle)
        assertFalse(addHidden.showLabel)
        assertFalse(addHidden.showAdd)
        assertTrue(addHidden.showUnit)
        assertTrue(addHidden.balanceTextSizeSp >= 1f)

        val compact = plan(110f, 40f, 1f, "1.135")
        assertFalse(compact.showLabel)
        assertFalse(compact.showSubtitle)
        assertFalse(compact.showAdd)
        assertFalse(compact.showBar)
        assertTrue(compact.showUnit)
    }

    @Test
    fun hiddenPartsAlwaysRespectThePriorityOrder() {
        for (width in 40..600 step 20) {
            for (height in 40..600 step 20) {
                for (fontScale in fontScales) {
                    for (text in texts) {
                        val result = plan(width.toFloat(), height.toFloat(), fontScale, text)
                        if (result.showSubtitle) {
                            assertTrue("subtitle without label at ${width}x$height", result.showLabel)
                            assertTrue("subtitle without add at ${width}x$height", result.showAdd)
                        }
                        if (result.showLabel) {
                            assertTrue("label without add at ${width}x$height", result.showAdd)
                        }
                        if (result.showAdd) {
                            assertTrue("add without unit at ${width}x$height", result.showUnit)
                        }
                        if (result.variant == WidgetVariant.COMPACT) {
                            assertFalse(result.showLabel)
                            assertFalse(result.showSubtitle)
                            assertFalse(result.showAdd)
                            assertFalse(result.showBar)
                        }
                        if (result.showBar) {
                            assertEquals(WidgetVariant.FULL_BAR, result.variant)
                        }
                    }
                }
            }
        }
    }

    @Test
    fun variantAndFigureNeverShrinkWhenTheWidgetGrows() {
        val fonts = listOf(0.85f, 1.0f, 1.5f, 2.0f)
        for (text in texts) {
            for (fontScale in fonts) {
                for (width in 40..560 step 40) {
                    for (height in 40..560 step 40) {
                        val base = plan(width.toFloat(), height.toFloat(), fontScale, text)
                        val wider = plan((width + 40).toFloat(), height.toFloat(), fontScale, text)
                        val taller = plan(width.toFloat(), (height + 40).toFloat(), fontScale, text)
                        assertTrue(
                            "variant shrank on width at ${width}x$height text=$text",
                            variantRank(wider.variant) >= variantRank(base.variant),
                        )
                        assertTrue(
                            "variant shrank on height at ${width}x$height text=$text",
                            variantRank(taller.variant) >= variantRank(base.variant),
                        )
                        if (wider.variant == base.variant) {
                            assertTrue(
                                "text size shrank on width at ${width}x$height fs=$fontScale text=$text: ${base.balanceTextSizeSp} -> ${wider.balanceTextSizeSp}",
                                wider.balanceTextSizeSp >= base.balanceTextSizeSp - 0.01f,
                            )
                        }
                        if (taller.variant == base.variant) {
                            assertTrue(
                                "text size shrank on height at ${width}x$height fs=$fontScale text=$text: ${base.balanceTextSizeSp} -> ${taller.balanceTextSizeSp}",
                                taller.balanceTextSizeSp >= base.balanceTextSizeSp - 0.01f,
                            )
                        }
                    }
                }
            }
        }
    }

    @Test
    fun invalidSizesAndFontScalesFallBackSafely() {
        val reference = plan(250f, 110f, 1f, "1.135")
        assertEquals(reference, plan(0f, 0f, 1f, "1.135"))
        assertEquals(reference, plan(-10f, -20f, 1f, "1.135"))
        assertEquals(reference, plan(Float.NaN, Float.NaN, 1f, "1.135"))
        assertEquals(reference, plan(Float.POSITIVE_INFINITY, Float.NEGATIVE_INFINITY, 1f, "1.135"))
        assertEquals(reference, plan(250f, 110f, 0f, "1.135"))
        assertEquals(reference, plan(250f, 110f, -2f, "1.135"))
        assertEquals(reference, plan(250f, 110f, Float.NaN, "1.135"))
        assertEquals(reference, plan(250f, 110f, Float.POSITIVE_INFINITY, "1.135"))
        assertEquals(WidgetVariant.FULL, reference.variant)
        val negativeLengths = WidgetLayoutPlanner.plan(250f, 110f, 1f, -5, -5)
        val coercedLengths = WidgetLayoutPlanner.plan(250f, 110f, 1f, 1, 0)
        assertEquals(coercedLengths, negativeLengths)
    }

    @Test
    fun veryLongFigureStaysVisibleByDroppingSecondaryParts() {
        val longText = "−123.456"
        val result = plan(110f, 40f, 2.0f, longText)
        assertEquals(WidgetVariant.COMPACT, result.variant)
        assertTrue(result.balanceTextSizeSp > 0f)
        assertTrue(result.estimatedWidthDp <= 110.01f)
        assertTrue(result.estimatedHeightDp <= 40.01f)
    }

    @Test
    fun progressClampsAndIgnoresStaleOrInvalidSummaries() {
        assertEquals(0, WidgetProvider.progressPercent(0.0, 1000.0))
        assertEquals(0, WidgetProvider.progressPercent(-1.0, 1000.0))
        assertEquals(0, WidgetProvider.progressPercent(Double.NaN, 1000.0))
        assertEquals(0, WidgetProvider.progressPercent(2000.0, -1.0))
        assertEquals(0, WidgetProvider.progressPercent(2000.0, 0.0))
        assertEquals(50, WidgetProvider.progressPercent(2000.0, 1000.0))
        assertEquals(100, WidgetProvider.progressPercent(2000.0, 2500.0))
        assertEquals(100, WidgetProvider.progressPercent(1.0, 1_000_000.0))
    }
}
