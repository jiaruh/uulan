package com.uulan.app.model

import android.content.Context
import android.content.SharedPreferences

/**
 * Android-specific touch & mobile UX preferences stored in SharedPreferences.
 */
data class MobileControlPrefs(
    val touchMode: TouchMode = TouchMode.Trackpad,
    val sensitivity: Float = 1.0f,
    val naturalScroll: Boolean = true,
    val hapticFeedback: Boolean = true,
    val keepScreenOn: Boolean = true,
    /** Landscape: the quick rail is folded into a small handle on the right edge. */
    val quickRailCollapsed: Boolean = false,
)

class MobilePrefsStore(context: Context) {
    private val prefs: SharedPreferences =
        context.applicationContext.getSharedPreferences("uulan_mobile_prefs", Context.MODE_PRIVATE)

    fun load(): MobileControlPrefs = MobileControlPrefs(
        touchMode = TouchMode.fromId(prefs.getString(KEY_TOUCH_MODE, null)),
        sensitivity = prefs.getFloat(KEY_SENSITIVITY, 1.0f).coerceIn(0.25f, 3.0f),
        naturalScroll = prefs.getBoolean(KEY_NATURAL_SCROLL, true),
        hapticFeedback = prefs.getBoolean(KEY_HAPTIC, true),
        keepScreenOn = prefs.getBoolean(KEY_KEEP_SCREEN_ON, true),
        quickRailCollapsed = prefs.getBoolean(KEY_QUICK_RAIL_COLLAPSED, false),
    )

    fun save(value: MobileControlPrefs) {
        prefs.edit()
            .putString(KEY_TOUCH_MODE, value.touchMode.id)
            .putFloat(KEY_SENSITIVITY, value.sensitivity.coerceIn(0.25f, 3.0f))
            .putBoolean(KEY_NATURAL_SCROLL, value.naturalScroll)
            .putBoolean(KEY_HAPTIC, value.hapticFeedback)
            .putBoolean(KEY_KEEP_SCREEN_ON, value.keepScreenOn)
            .putBoolean(KEY_QUICK_RAIL_COLLAPSED, value.quickRailCollapsed)
            .apply()
    }

    companion object {
        private const val KEY_TOUCH_MODE = "touch_mode"
        private const val KEY_SENSITIVITY = "sensitivity"
        private const val KEY_NATURAL_SCROLL = "natural_scroll"
        private const val KEY_HAPTIC = "haptic"
        private const val KEY_KEEP_SCREEN_ON = "keep_screen_on"
        private const val KEY_QUICK_RAIL_COLLAPSED = "quick_rail_collapsed"
    }
}
