package com.budscontrol.app

import android.content.Context

/** Small app settings. */
object Prefs {
    private fun prefs(ctx: Context) = ctx.getSharedPreferences("settings", Context.MODE_PRIVATE)

    /** The chosen buds' Bluetooth address, or null before the user picks them. */
    fun device(ctx: Context): String? = prefs(ctx).getString("device", null)
    fun setDevice(ctx: Context, address: String) = prefs(ctx).edit().putString("device", address).apply()

    fun autoPause(ctx: Context) = prefs(ctx).getBoolean("autoPause", true)
    fun setAutoPause(ctx: Context, on: Boolean) = prefs(ctx).edit().putBoolean("autoPause", on).apply()

    /** Resume even if both buds went into the case (usually means "done for now"). Off by default. */
    fun resumeAfterBoth(ctx: Context) = prefs(ctx).getBoolean("resumeAfterBoth", false)
    fun setResumeAfterBoth(ctx: Context, on: Boolean) = prefs(ctx).edit().putBoolean("resumeAfterBoth", on).apply()
}
