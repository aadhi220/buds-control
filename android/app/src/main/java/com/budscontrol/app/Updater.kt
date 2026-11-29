package com.budscontrol.app

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.Settings
import androidx.core.content.FileProvider
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest

/**
 * In-app updates from the project's GitHub releases. Only runs when the user taps the button.
 * The APK is installed only if it matches the release's SHA256SUMS.txt; Android then shows its
 * own install confirmation, and only accepts it because it is signed with the same key.
 */
object Updater {
    private const val REPO = "aadhi220/buds-control"

    fun currentVersion(ctx: Context): String =
        ctx.packageManager.getPackageInfo(ctx.packageName, 0).versionName ?: "0"

    fun isNewer(latest: String, current: String): Boolean {
        fun parts(v: String) = v.trimStart('v').split(".").map { it.toIntOrNull() ?: 0 }
        val a = parts(latest)
        val b = parts(current)
        for (i in 0 until maxOf(a.size, b.size)) {
            val x = a.getOrElse(i) { 0 }
            val y = b.getOrElse(i) { 0 }
            if (x != y) return x > y
        }
        return false
    }

    private fun get(url: String): ByteArray {
        val c = URL(url).openConnection() as HttpURLConnection
        c.setRequestProperty("User-Agent", "BudsControl-Updater")
        c.connectTimeout = 15_000
        c.readTimeout = 30_000
        c.instanceFollowRedirects = true
        try {
            if (c.responseCode != 200) error("GitHub answered ${c.responseCode}")
            return c.inputStream.use { it.readBytes() }
        } finally {
            c.disconnect()
        }
    }

    /** Latest released version, e.g. "1.3.1". */
    suspend fun latest(): String = withContext(Dispatchers.IO) {
        val json = JSONObject(String(get("https://api.github.com/repos/$REPO/releases/latest")))
        json.getString("tag_name").trimStart('v')
    }

    /** Downloads and verifies the APK for [version]; returns the file to install. */
    suspend fun download(ctx: Context, version: String): File = withContext(Dispatchers.IO) {
        val base = "https://github.com/$REPO/releases/download/v$version"
        val name = "BudsControl-$version-android.apk"
        val expected = String(get("$base/SHA256SUMS.txt")).lineSequence()
            .firstOrNull { it.trimEnd().endsWith(name) }?.split(Regex("\\s+"))?.firstOrNull()?.lowercase()
            ?: error("the release has no checksum for the Android app")
        val apk = get("$base/$name")
        val actual = MessageDigest.getInstance("SHA-256").digest(apk).joinToString("") { "%02x".format(it) }
        if (actual != expected) error("the download didn't match its checksum, so it wasn't installed")
        val dir = File(ctx.cacheDir, "updates").apply { mkdirs() }
        dir.listFiles()?.forEach { it.delete() } // keep only the newest download
        File(dir, name).apply { writeBytes(apk) }
    }

    /** True if Android lets this app open the installer; otherwise sends the user to that setting. */
    fun ensureInstallAllowed(ctx: Context): Boolean {
        if (ctx.packageManager.canRequestPackageInstalls()) return true
        ctx.startActivity(
            Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${ctx.packageName}"))
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
        )
        return false
    }

    /** Opens Android's installer for the downloaded APK. */
    fun install(ctx: Context, apk: File) {
        val uri = FileProvider.getUriForFile(ctx, "${ctx.packageName}.updates", apk)
        ctx.startActivity(
            Intent(Intent.ACTION_VIEW).setDataAndType(uri, "application/vnd.android.package-archive")
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK),
        )
    }
}
