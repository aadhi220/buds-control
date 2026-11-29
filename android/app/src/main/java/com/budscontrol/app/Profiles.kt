package com.budscontrol.app

import android.content.Context
import android.content.Intent
import android.content.pm.ShortcutInfo
import android.content.pm.ShortcutManager
import android.graphics.drawable.Icon
import android.net.Uri
import org.json.JSONArray
import org.json.JSONObject

/**
 * A saved combination of settings applied in one go, e.g. "Commute" = noise cancelling + Deep Bass.
 * Null fields are left unchanged when the profile is applied.
 */
data class Profile(
    val name: String,
    val anc: Int? = null,
    val dynamicAudio: Boolean? = null,
    val eq: Int? = null,
    val gameMode: Boolean? = null,
) {
    fun describe(): String = listOfNotNull(
        anc?.let { BudsService.ancLabel(it) },
        dynamicAudio?.let { if (it) "Dynamic audio" else null },
        eq?.takeIf { dynamicAudio != true }?.let { e -> Protocol.EQ_PRESETS.firstOrNull { it.first == e }?.second },
        gameMode?.let { if (it) "Game mode" else "No game mode" },
    ).joinToString(" · ")

    fun toJson() = JSONObject().apply {
        put("name", name)
        anc?.let { put("anc", it) }
        dynamicAudio?.let { put("dynamicAudio", it) }
        eq?.let { put("eq", it) }
        gameMode?.let { put("gameMode", it) }
    }

    companion object {
        fun fromJson(o: JSONObject) = Profile(
            name = o.getString("name"),
            anc = o.optInt("anc", -1).takeIf { it >= 0 },
            dynamicAudio = if (o.has("dynamicAudio")) o.getBoolean("dynamicAudio") else null,
            eq = o.optInt("eq", -1).takeIf { it >= 0 },
            gameMode = if (o.has("gameMode")) o.getBoolean("gameMode") else null,
        )

        /** Snapshot of the buds' current sound settings. */
        fun from(name: String, s: BudsState) = Profile(name, s.anc, s.dynamicAudio, s.eq, s.gameMode)
    }
}

object Profiles {
    private const val PREFS = "profiles"

    fun load(ctx: Context): List<Profile> {
        val raw = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString("list", null) ?: return defaults()
        return runCatching {
            val a = JSONArray(raw)
            (0 until a.length()).map { Profile.fromJson(a.getJSONObject(it)) }
        }.getOrElse { defaults() }
    }

    fun save(ctx: Context, list: List<Profile>) {
        val a = JSONArray().apply { list.forEach { put(it.toJson()) } }
        ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().putString("list", a.toString()).apply()
        publishShortcuts(ctx, list)
    }

    fun find(ctx: Context, name: String) = load(ctx).firstOrNull { it.name.equals(name, ignoreCase = true) }

    private fun defaults() = listOf(
        Profile("Commute", anc = Protocol.Anc.ON),
        Profile("Office", anc = Protocol.Anc.TRANSPARENCY),
        Profile("Gaming", anc = Protocol.Anc.OFF, gameMode = true),
    )

    fun apply(link: BudsLink, p: Profile) {
        p.anc?.let { link.setAnc(it) }
        p.gameMode?.let { link.setMisc(Protocol.Misc.GAME_MODE, it) }
        p.dynamicAudio?.let { link.setMisc(Protocol.Misc.DYNAMIC_AUDIO, it) }
        if (p.dynamicAudio != true) p.eq?.let { eq ->
            val s = link.state.value
            if (eq == Protocol.EQ_CUSTOM) {
                (s.customEqs.firstOrNull { it.active } ?: s.customEqs.firstOrNull())?.let { link.setCustomEq(it, it.gains) }
            } else link.setEq(eq)
        }
    }

    /** Long-press shortcuts on the launcher icon; assistants and automation apps can also use them. */
    fun publishShortcuts(ctx: Context, list: List<Profile> = load(ctx)) {
        val sm = ctx.getSystemService(ShortcutManager::class.java) ?: return
        val shortcuts = list.take(maxOf(0, sm.maxShortcutCountPerActivity - 3)).mapIndexed { i, p ->
            ShortcutInfo.Builder(ctx, "profile_${p.name}")
                .setShortLabel(p.name)
                .setLongLabel("Buds: ${p.name}")
                .setIcon(Icon.createWithResource(ctx, R.drawable.ic_launcher_fg))
                .setRank(i)
                .setIntent(Intent(Intent.ACTION_VIEW, Commands.uri("profile/${p.name}"), ctx, CommandActivity::class.java))
                .build()
        }
        runCatching { sm.dynamicShortcuts = shortcuts }
    }
}
