package com.budscontrol.app

import android.content.Context
import java.io.File

/**
 * Battery history: a small CSV in app storage, appended only when a level changes.
 * Lines are `unixSeconds,left,right,case` with -1 for unknown.
 */
object History {
    private const val MAX_BYTES = 512 * 1024
    private var last: List<Int?>? = null

    private fun file(ctx: Context) = File(ctx.filesDir, "battery.csv")

    data class Sample(val t: Long, val levels: List<Int?>)

    @Synchronized
    fun record(ctx: Context, battery: List<Protocol.Battery?>) {
        val levels = battery.map { it?.level }
        if (levels.all { it == null } || levels == last) return
        last = levels
        val f = file(ctx)
        if (f.length() > MAX_BYTES) {
            val lines = f.readLines()
            f.writeText(lines.drop(lines.size / 2).joinToString("\n", postfix = "\n"))
        }
        f.appendText("${System.currentTimeMillis() / 1000},${levels.joinToString(",") { (it ?: -1).toString() }}\n")
    }

    fun load(ctx: Context, spanSeconds: Long): List<Sample> {
        val f = file(ctx)
        if (!f.exists()) return emptyList()
        val cutoff = System.currentTimeMillis() / 1000 - spanSeconds
        return f.readLines().mapNotNull { line ->
            val v = line.split(",").mapNotNull { it.trim().toLongOrNull() }
            if (v.size != 4 || v[0] < cutoff) null
            else Sample(v[0], v.drop(1).map { x -> x.toInt().takeIf { it in 1..100 } }) // 0 = not reporting
        }
    }
}
