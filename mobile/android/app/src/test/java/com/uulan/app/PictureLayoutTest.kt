package com.uulan.app

import com.uulan.app.input.PictureLayout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class PictureLayoutTest {
    @Test
    fun letterboxedFitAndMapping() {
        val layout = PictureLayout().apply {
            viewWidth = 1000
            viewHeight = 1000
            pictureWidth = 1920
            pictureHeight = 1080
        }
        val fitted = layout.fitted()
        assertEquals(0f, fitted.left, 0.5f)
        assertEquals(1000f, fitted.width, 0.5f)
        assertEquals(562.5f, fitted.height, 0.5f)
        assertEquals(218.75f, fitted.top, 0.5f)

        val (cx, cy) = layout.toRemote(500f, 500f)
        assertEquals(0.5f, cx, 0.01f)
        assertEquals(0.5f, cy, 0.01f)

        // Points outside letterbox clamp to 0..1
        val (topX, topY) = layout.toRemote(500f, 0f)
        assertEquals(0.5f, topX, 0.01f)
        assertEquals(0f, topY, 0.001f)

        val (u16x, u16y) = layout.toRemoteU16(1000f, 1000f)
        assertEquals(65535, u16x)
        assertEquals(65535, u16y)
    }

    @Test
    fun zoomClampsTo1x4xAndMapsPannedCenter() {
        val layout = PictureLayout().apply {
            viewWidth = 1920
            viewHeight = 1080
            pictureWidth = 1920
            pictureHeight = 1080
        }
        layout.zoom = 10f
        assertEquals(4f, layout.zoom, 0.001f)
        layout.zoom = 0.2f
        assertEquals(1f, layout.zoom, 0.001f)

        layout.zoomAt(2f, 0.75f, 0.25f)
        assertTrue(layout.movable())
        val (cx, cy) = layout.centre()
        assertEquals(0.75f, cx, 0.01f)
        assertEquals(0.25f, cy, 0.01f)

        val (rx, ry) = layout.toRemote(960f, 540f)
        assertEquals(0.75f, rx, 0.01f)
        assertEquals(0.25f, ry, 0.01f)
    }

    @Test
    fun coveredBottomBringsCursorIntoSight() {
        val layout = PictureLayout().apply {
            viewWidth = 1080
            viewHeight = 2000
            pictureWidth = 1920
            pictureHeight = 1080
            coveredBottom = 900f
        }
        layout.bringIntoSight(0.95f, 40f)
        val shown = layout.shown()
        val cursorViewY = shown.top + 0.95f * shown.height
        assertTrue(cursorViewY <= 2000f - 900f)

        layout.coveredBottom = 0f
        layout.clampPan()
        assertFalse(layout.movable())
        assertEquals(0f, layout.panY, 0.5f)
    }

    @Test
    fun coveredRightShiftsPictureLeftWithoutShrinking() {
        val layout = PictureLayout().apply {
            viewWidth = 2670
            viewHeight = 1200
            pictureWidth = 2560
            pictureHeight = 1440
        }
        val centered = layout.fitted()
        assertEquals(267.5f, centered.left, 1f)
        assertEquals(2133.3f, centered.width, 1f)
        assertEquals(1200f, centered.height, 0.5f)

        // Sidebar takes 500px on the right -> shifts left into black margin (2670 - 500 - 2133.33 = 36.67)
        layout.coveredRight = 500f
        val shifted500 = layout.fitted()
        assertEquals(36.67f, shifted500.left, 1f)
        assertEquals(centered.width, shifted500.width, 0.5f)
        assertEquals(centered.height, shifted500.height, 0.5f)

        // Sidebar takes 600px (> total black margin) -> clamps cleanly to left edge (x=0), size unchanged
        layout.coveredRight = 600f
        val shifted600 = layout.fitted()
        assertEquals(0f, shifted600.left, 0.5f)
        assertEquals(centered.width, shifted600.width, 0.5f)
        assertEquals(centered.height, shifted600.height, 0.5f)
    }
}
