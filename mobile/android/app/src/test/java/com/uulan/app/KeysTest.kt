package com.uulan.app

import android.view.KeyEvent
import com.uulan.app.input.Keys
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class KeysTest {
    @Test
    fun extendedScancodesFollowProtocolE0Encoding() {
        assertEquals(0xE04B, Keys.LEFT)
        assertEquals(0xE04D, Keys.RIGHT)
        assertEquals(0xE048, Keys.UP)
        assertEquals(0xE050, Keys.DOWN)
        assertEquals(0xE05B, Keys.WIN)
        assertTrue(Keys.isExtended(Keys.LEFT))
        assertTrue(Keys.isExtended(Keys.WIN))
        assertFalse(Keys.isExtended(Keys.CTRL))
    }

    @Test
    fun physicalKeyCodesMapAccurately() {
        assertEquals(0x1E, Keys.forPhysicalKeyCode(KeyEvent.KEYCODE_A))
        assertEquals(0x2C, Keys.forPhysicalKeyCode(KeyEvent.KEYCODE_Z))
        assertEquals(0x0B, Keys.forPhysicalKeyCode(KeyEvent.KEYCODE_0))
        assertEquals(Keys.ESC, Keys.forPhysicalKeyCode(KeyEvent.KEYCODE_ESCAPE))
        assertEquals(Keys.F[0], Keys.forPhysicalKeyCode(KeyEvent.KEYCODE_F1))
        assertEquals(Keys.F[11], Keys.forPhysicalKeyCode(KeyEvent.KEYCODE_F12))
        assertEquals(Keys.WIN, Keys.forPhysicalKeyCode(KeyEvent.KEYCODE_META_LEFT))
        assertEquals(Keys.ENTER_NUMPAD, Keys.forPhysicalKeyCode(KeyEvent.KEYCODE_NUMPAD_ENTER))
        assertNull(Keys.forPhysicalKeyCode(KeyEvent.KEYCODE_VOLUME_UP))
    }

    @Test
    fun charToScancodeHandlesShiftedAndPlainKeys() {
        assertEquals(0x1E to false, Keys.forChar('a'))
        assertEquals(0x1E to true, Keys.forChar('A'))
        assertEquals(0x02 to true, Keys.forChar('!'))
        assertEquals(Keys.SPACE to false, Keys.forChar(' '))
        assertNull(Keys.forChar('中'))
    }
}
