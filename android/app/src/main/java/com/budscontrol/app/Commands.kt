package com.budscontrol.app

import android.app.Activity
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.util.Log
import android.widget.Toast

/**
 * One command language for everything outside the app's own screen: launcher shortcuts,
 * the widget, deep links (`budscontrol://anc/on`) and automation apps (broadcast intents).
 *
 *   anc/off | anc/transparency | anc/on | anc/cycle
 *   eq/original | eq/deep-bass | eq/serenade | eq/clear-bass | eq/custom
 *   dynamic/on | dynamic/off      game/on | game/off      wind/on | wind/off
 *   profile/<name>
 */
object Commands {
    const val SCHEME = "budscontrol"
    const val ACTION = "com.budscontrol.app.COMMAND"
    const val EXTRA = "command"

    fun uri(command: String): Uri = Uri.parse("$SCHEME://$command")

    /** Runs a command; returns a short description, or null if it was not understood. */
    fun run(ctx: Context, command: String): String? {
        val app = BudsApp.of(ctx)
        val link = app.link
        if (!link.running) {
            link.start() // works while this process is alive; the service keeps it alive
            app.startBackground()
        }
        val parts = command.trim().trim('/').split("/", limit = 2)
        val arg = parts.getOrNull(1)?.lowercase()?.replace(' ', '-') ?: ""
        fun onOff(f: (Boolean) -> Unit, label: String): String? = when (arg) {
            "on" -> { f(true); "$label on" }
            "off" -> { f(false); "$label off" }
            else -> null
        }
        return when (parts[0].lowercase()) {
            "anc", "noise" -> when (arg) {
                "off" -> { link.setAnc(Protocol.Anc.OFF); "Noise control off" }
                "transparency", "ambient" -> { link.setAnc(Protocol.Anc.TRANSPARENCY); "Transparency" }
                "on", "anc", "cancelling", "noise-cancelling" -> { link.setAnc(Protocol.Anc.ON); "Noise cancelling" }
                "cycle", "next" -> { link.cycleAnc(); "Next noise mode" }
                else -> null
            }
            "eq" -> {
                val preset = Protocol.EQ_PRESETS.firstOrNull { it.second.lowercase().replace(' ', '-') == arg }
                    ?: Protocol.EQ_PRESETS.firstOrNull { arg == "original" && it.first == 0 }
                preset?.let {
                    Profiles.apply(link, Profile("eq", dynamicAudio = false, eq = it.first)); "EQ ${it.second}"
                }
            }
            "dynamic" -> onOff({ link.setMisc(Protocol.Misc.DYNAMIC_AUDIO, it) }, "Dynamic audio")
            "game" -> onOff({ link.setMisc(Protocol.Misc.GAME_MODE, it) }, "Game mode")
            "wind" -> onOff({ link.setMisc(Protocol.Misc.WIND_NOISE, it) }, "Wind noise reduction")
            "profile" -> Profiles.find(ctx, parts.getOrNull(1) ?: "")?.let { Profiles.apply(link, it); "Profile ${it.name}" }
            else -> null
        }
    }
}

/** Handles `budscontrol://…` links and shortcuts without showing a screen. */
class CommandActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val data = intent?.data
        val command = if (data?.scheme == Commands.SCHEME) "${data.host ?: ""}${data.path ?: ""}" else null
        val result = command?.let { Commands.run(this, Uri.decode(it)) }
        Toast.makeText(this, result ?: "Buds Control: unknown command", Toast.LENGTH_SHORT).show()
        finish()
    }
}

/**
 * For automation apps (Tasker, MacroDroid, Routines): send a broadcast with
 * action `com.budscontrol.app.COMMAND` and string extra `command`, e.g. `anc/on`.
 */
class AutomationReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != Commands.ACTION) return
        val command = intent.getStringExtra(Commands.EXTRA) ?: intent.data?.let { "${it.host}${it.path ?: ""}" } ?: return
        val result = Commands.run(context, command)
        Log.i("BudsControl", "automation '$command' -> ${result ?: "not understood"}")
    }
}
