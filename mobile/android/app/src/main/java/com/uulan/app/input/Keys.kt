package com.uulan.app.input

import android.view.KeyEvent

/**
 * PC Set-1 scancode table matching `PROTOCOL.md` (`0xE0` high byte for extended keys, e.g. `0xE04B` = Left).
 */
object Keys {
    const val ESC = 0x01
    const val BACKSPACE = 0x0E
    const val TAB = 0x0F
    const val ENTER = 0x1C
    const val CTRL = 0x1D
    const val SHIFT = 0x2A
    const val SHIFT_RIGHT = 0x36
    const val ALT = 0x38
    const val SPACE = 0x39
    const val CAPS_LOCK = 0x3A
    const val SCROLL_LOCK = 0x46
    const val NUM_LOCK = 0x45

    // Extended keys encoded with 0xE0 in the high byte.
    const val CTRL_RIGHT = 0xE01D
    const val ALT_RIGHT = 0xE038
    const val PRINT_SCREEN = 0xE037
    const val HOME = 0xE047
    const val UP = 0xE048
    const val PAGE_UP = 0xE049
    const val LEFT = 0xE04B
    const val RIGHT = 0xE04D
    const val END = 0xE04F
    const val DOWN = 0xE050
    const val PAGE_DOWN = 0xE051
    const val INSERT = 0xE052
    const val DELETE = 0xE053
    const val WIN = 0xE05B
    const val WIN_RIGHT = 0xE05C
    const val MENU = 0xE05D
    const val ENTER_NUMPAD = 0xE01C
    const val DIVIDE_NUMPAD = 0xE035

    val F = intArrayOf(0x3B, 0x3C, 0x3D, 0x3E, 0x3F, 0x40, 0x41, 0x42, 0x43, 0x44, 0x57, 0x58)

    private val LETTER_SCANCODES = intArrayOf(
        0x1E, 0x30, 0x2E, 0x20, 0x12, 0x21, 0x22, 0x23, 0x17, 0x24, 0x25, 0x26, 0x32,
        0x31, 0x18, 0x19, 0x10, 0x13, 0x1F, 0x14, 0x16, 0x2F, 0x11, 0x2D, 0x15, 0x2C,
    )

    private val NUMPAD_DIGITS_1_9 = intArrayOf(
        0x4F, 0x50, 0x51, 0x4B, 0x4C, 0x4D, 0x47, 0x48, 0x49,
    )

    private const val ROW1 = "1234567890-="
    private const val ROW1_SHIFTED = "!@#$%^&*()_+"
    private const val ROW2 = "qwertyuiop[]"
    private const val ROW2_SHIFTED = "QWERTYUIOP{}"
    private const val ROW3 = "asdfghjkl;'`"
    private const val ROW3_SHIFTED = "ASDFGHJKL:\"~"
    private const val ROW4 = "\\zxcvbnm,./"
    private const val ROW4_SHIFTED = "|ZXCVBNM<>?"

    private val ROW1_CODES = intArrayOf(0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, 0x0C, 0x0D)
    private val ROW2_CODES = intArrayOf(0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1A, 0x1B)
    private val ROW3_CODES = intArrayOf(0x1E, 0x1F, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28, 0x29)
    private val ROW4_CODES = intArrayOf(0x2B, 0x2C, 0x2D, 0x2E, 0x2F, 0x30, 0x31, 0x32, 0x33, 0x34, 0x35)

    fun isExtended(scancode: Int): Boolean = (scancode and 0xFF00) == 0xE000

    fun isModifier(scancode: Int): Boolean =
        scancode == CTRL || scancode == CTRL_RIGHT ||
            scancode == SHIFT || scancode == SHIFT_RIGHT ||
            scancode == ALT || scancode == ALT_RIGHT ||
            scancode == WIN || scancode == WIN_RIGHT

    /** Maps a printable ASCII character to `(scancode, needsShift)` on a US keyboard layout. */
    fun forChar(c: Char): Pair<Int, Boolean>? {
        when (c) {
            ' ' -> return SPACE to false
            '\n' -> return ENTER to false
            '\t' -> return TAB to false
        }
        val rows = listOf(
            Triple(ROW1, ROW1_SHIFTED, ROW1_CODES),
            Triple(ROW2, ROW2_SHIFTED, ROW2_CODES),
            Triple(ROW3, ROW3_SHIFTED, ROW3_CODES),
            Triple(ROW4, ROW4_SHIFTED, ROW4_CODES),
        )
        for ((plain, shifted, codes) in rows) {
            val i = plain.indexOf(c)
            if (i >= 0) return codes[i] to false
            val j = shifted.indexOf(c)
            if (j >= 0) return codes[j] to true
        }
        return null
    }

    /** Maps Android physical [KeyEvent] keyCode to PC Set-1 scancode (with `0xE0` high byte if extended). */
    fun forPhysicalKeyCode(keyCode: Int): Int? {
        if (keyCode in KeyEvent.KEYCODE_A..KeyEvent.KEYCODE_Z) {
            return LETTER_SCANCODES[keyCode - KeyEvent.KEYCODE_A]
        }
        if (keyCode in KeyEvent.KEYCODE_1..KeyEvent.KEYCODE_9) {
            return 0x02 + (keyCode - KeyEvent.KEYCODE_1)
        }
        if (keyCode in KeyEvent.KEYCODE_F1..KeyEvent.KEYCODE_F12) {
            return F[keyCode - KeyEvent.KEYCODE_F1]
        }
        if (keyCode in KeyEvent.KEYCODE_NUMPAD_1..KeyEvent.KEYCODE_NUMPAD_9) {
            return NUMPAD_DIGITS_1_9[keyCode - KeyEvent.KEYCODE_NUMPAD_1]
        }
        return when (keyCode) {
            KeyEvent.KEYCODE_0 -> 0x0B
            KeyEvent.KEYCODE_MINUS -> 0x0C
            KeyEvent.KEYCODE_EQUALS -> 0x0D
            KeyEvent.KEYCODE_LEFT_BRACKET -> 0x1A
            KeyEvent.KEYCODE_RIGHT_BRACKET -> 0x1B
            KeyEvent.KEYCODE_BACKSLASH -> 0x2B
            KeyEvent.KEYCODE_SEMICOLON -> 0x27
            KeyEvent.KEYCODE_APOSTROPHE -> 0x28
            KeyEvent.KEYCODE_GRAVE -> 0x29
            KeyEvent.KEYCODE_COMMA -> 0x33
            KeyEvent.KEYCODE_PERIOD -> 0x34
            KeyEvent.KEYCODE_SLASH -> 0x35
            KeyEvent.KEYCODE_DEL -> BACKSPACE
            KeyEvent.KEYCODE_FORWARD_DEL -> DELETE
            KeyEvent.KEYCODE_ENTER -> ENTER
            KeyEvent.KEYCODE_NUMPAD_ENTER -> ENTER_NUMPAD
            KeyEvent.KEYCODE_TAB -> TAB
            KeyEvent.KEYCODE_ESCAPE -> ESC
            KeyEvent.KEYCODE_SPACE -> SPACE
            KeyEvent.KEYCODE_DPAD_UP -> UP
            KeyEvent.KEYCODE_DPAD_DOWN -> DOWN
            KeyEvent.KEYCODE_DPAD_LEFT -> LEFT
            KeyEvent.KEYCODE_DPAD_RIGHT -> RIGHT
            KeyEvent.KEYCODE_MOVE_HOME -> HOME
            KeyEvent.KEYCODE_MOVE_END -> END
            KeyEvent.KEYCODE_PAGE_UP -> PAGE_UP
            KeyEvent.KEYCODE_PAGE_DOWN -> PAGE_DOWN
            KeyEvent.KEYCODE_INSERT -> INSERT
            KeyEvent.KEYCODE_SYSRQ -> PRINT_SCREEN
            KeyEvent.KEYCODE_MENU -> MENU
            KeyEvent.KEYCODE_CAPS_LOCK -> CAPS_LOCK
            KeyEvent.KEYCODE_NUM_LOCK -> NUM_LOCK
            KeyEvent.KEYCODE_SCROLL_LOCK -> SCROLL_LOCK
            KeyEvent.KEYCODE_SHIFT_LEFT -> SHIFT
            KeyEvent.KEYCODE_SHIFT_RIGHT -> SHIFT_RIGHT
            KeyEvent.KEYCODE_CTRL_LEFT -> CTRL
            KeyEvent.KEYCODE_CTRL_RIGHT -> CTRL_RIGHT
            KeyEvent.KEYCODE_ALT_LEFT -> ALT
            KeyEvent.KEYCODE_ALT_RIGHT -> ALT_RIGHT
            KeyEvent.KEYCODE_META_LEFT -> WIN
            KeyEvent.KEYCODE_META_RIGHT -> WIN_RIGHT
            KeyEvent.KEYCODE_NUMPAD_0 -> 0x52
            KeyEvent.KEYCODE_NUMPAD_DOT -> 0x53
            KeyEvent.KEYCODE_NUMPAD_ADD -> 0x4E
            KeyEvent.KEYCODE_NUMPAD_SUBTRACT -> 0x4A
            KeyEvent.KEYCODE_NUMPAD_MULTIPLY -> 0x37
            KeyEvent.KEYCODE_NUMPAD_DIVIDE -> DIVIDE_NUMPAD
            else -> null
        }
    }
}
