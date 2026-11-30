package com.budscontrol.app

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.IBinder
import android.util.Log
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch

/**
 * Keeps the link alive while the app is closed and shows a quiet, ongoing notification with
 * battery and noise mode. The notification only updates when what it shows changes.
 */
class BudsService : Service() {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)
    private val link get() = BudsApp.of(this).link

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        val nm = getSystemService(NotificationManager::class.java)
        nm.createNotificationChannel(
            NotificationChannel(CHANNEL, "Buds status", NotificationManager.IMPORTANCE_LOW).apply {
                description = "Battery and noise mode of your earbuds"
                setShowBadge(false)
            },
        )
        try {
            startForeground(ID, build(link.state.value), ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE)
        } catch (e: Exception) { // permission revoked, or not allowed to start right now
            Log.w(TAG, "startForeground failed: $e")
            stopSelf()
            return
        }
        nm.createNotificationChannel(
            NotificationChannel(CHANNEL_ALERTS, "Low battery", NotificationManager.IMPORTANCE_DEFAULT).apply {
                description = "Alerts when an earbud is running low"
            },
        )
        link.start()
        Profiles.publishShortcuts(this)
        watchCase()
        scope.launch {
            link.state.map { Summary(it) }.distinctUntilChanged().collect { summary ->
                val s = link.state.value
                nm.notify(ID, build(s))
                BudsWidget.update(this@BudsService, s)
                if (summary.link == Link.Connected) {
                    History.record(this@BudsService, s.battery)
                    checkLowBattery(nm, s)
                }
            }
        }
    }

    private val lowAlerted = booleanArrayOf(false, false)

    // ---------------------------------------------------------------- case-based auto-pause

    /** Last settled reading: true = a bud is in the case. */
    private var settledInCase: Boolean? = null
    private var pausedAt = 0L
    /** Both buds were in the case at some point since we paused. */
    private var bothInCase = false

    /** Null while disconnected or unknown, so a dropped link is never mistaken for "out of the case". */
    private fun budInCase(s: BudsState): Boolean? =
        if (s.link != Link.Connected || s.wear.any { it == null }) null else s.wear.contains(0)

    /**
     * The T310 has no in-ear sensor, but it reports a bud entering or leaving the case at once.
     * In the case: pause what this phone is playing. Out again within 10 minutes: resume it.
     */
    private fun watchCase() = scope.launch {
        val audio = getSystemService(android.media.AudioManager::class.java)
        fun key(code: Int) {
            audio.dispatchMediaKeyEvent(android.view.KeyEvent(android.view.KeyEvent.ACTION_DOWN, code))
            audio.dispatchMediaKeyEvent(android.view.KeyEvent(android.view.KeyEvent.ACTION_UP, code))
        }
        // Recorded immediately: closing the lid can drop the link before the settle delay ends.
        launch {
            link.state.collect { s ->
                if (pausedAt > 0 && s.link == Link.Connected && s.wear.all { it == 0 }) bothInCase = true
            }
        }
        link.state.map { budInCase(it) }.distinctUntilChanged().collectLatest { inCase ->
            if (inCase == null) return@collectLatest
            if (settledInCase == null) { settledInCase = inCase; return@collectLatest }
            delay(CASE_SETTLE_MS) // the lid flickers the reading; a newer value cancels this
            if (settledInCase == inCase) return@collectLatest
            settledInCase = inCase
            if (!Prefs.autoPause(this@BudsService)) return@collectLatest
            val now = System.currentTimeMillis()
            if (inCase) {
                if (pausedAt == 0L && audio.isMusicActive) {
                    key(android.view.KeyEvent.KEYCODE_MEDIA_PAUSE)
                    pausedAt = now
                    bothInCase = false
                }
            } else {
                val allowed = !bothInCase || Prefs.resumeAfterBoth(this@BudsService)
                if (allowed && pausedAt > 0 && now - pausedAt <= RESUME_WINDOW_MS) key(android.view.KeyEvent.KEYCODE_MEDIA_PLAY)
                pausedAt = 0
                bothInCase = false
            }
        }
    }

    /** One alert per bud each time it drops to [LOW_BATTERY]; re-armed once it charges past [LOW_REARM]. */
    private fun checkLowBattery(nm: NotificationManager, s: BudsState) {
        listOf("Left", "Right").forEachIndexed { i, side ->
            val b = s.battery[i] ?: return@forEachIndexed
            if (b.charging || b.level > LOW_REARM) {
                lowAlerted[i] = false
            } else if (b.level <= LOW_BATTERY && !lowAlerted[i]) {
                lowAlerted[i] = true
                nm.notify(
                    ID_LOW + i,
                    Notification.Builder(this, CHANNEL_ALERTS)
                        .setSmallIcon(R.drawable.ic_launcher_fg)
                        .setContentTitle("Earbud battery low")
                        .setContentText("$side bud is at ${b.level}%")
                        .setAutoCancel(true)
                        .build(),
                )
            }
        }
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_CYCLE -> link.cycleAnc()
            ACTION_STOP -> {
                link.stop()
                stopForeground(STOP_FOREGROUND_REMOVE)
                stopSelf()
                return START_NOT_STICKY
            }
        }
        return START_STICKY
    }

    override fun onDestroy() {
        scope.cancel()
        super.onDestroy()
    }

    /** The parts of the state the notification shows. */
    private data class Summary(val link: Link, val name: String, val battery: List<Protocol.Battery?>, val anc: Int?) {
        constructor(s: BudsState) : this(s.link, s.name, s.battery, s.anc)
    }

    private fun build(s: BudsState): Notification {
        val open = PendingIntent.getActivity(
            this, 0, Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_IMMUTABLE,
        )
        fun action(id: String, code: Int) = PendingIntent.getService(
            this, code, Intent(this, BudsService::class.java).setAction(id), PendingIntent.FLAG_IMMUTABLE,
        )
        val connected = s.link == Link.Connected
        val text = if (connected) batteryText(s) else when (s.link) {
            Link.Connecting -> "Connecting…"
            Link.BluetoothOff -> "Bluetooth is off"
            Link.NoPermission -> "Open the app to allow Bluetooth"
            Link.Choose -> "Open the app to choose your buds"
            Link.NoDevice -> "Your buds aren't paired anymore"
            else -> "Waiting for buds to connect"
        }
        val b = Notification.Builder(this, CHANNEL)
            .setSmallIcon(R.drawable.ic_launcher_fg)
            .setContentTitle(s.name.ifEmpty { "realme Buds" } + if (connected) " · ${ancLabel(s.anc)}" else "")
            .setContentText(text)
            .setContentIntent(open)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setShowWhen(false)
            .setCategory(Notification.CATEGORY_STATUS)
            .setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE)
        if (connected) {
            b.addAction(Notification.Action.Builder(null, "Switch noise mode", action(ACTION_CYCLE, 1)).build())
        }
        b.addAction(Notification.Action.Builder(null, "Stop", action(ACTION_STOP, 2)).build())
        return b.build()
    }

    companion object {
        private const val TAG = "BudsService"
        private const val CHANNEL = "status"
        private const val ID = 1
        private const val ID_LOW = 10
        private const val CHANNEL_ALERTS = "alerts"
        private const val LOW_BATTERY = 15
        private const val LOW_REARM = 20
        private const val CASE_SETTLE_MS = 1_000L
        private const val RESUME_WINDOW_MS = 10 * 60_000L
        const val ACTION_CYCLE = "com.budscontrol.app.CYCLE_ANC"
        const val ACTION_STOP = "com.budscontrol.app.STOP"

        fun ancLabel(anc: Int?) = when (anc) {
            Protocol.Anc.OFF -> "Noise control off"
            Protocol.Anc.TRANSPARENCY -> "Transparency"
            Protocol.Anc.ON -> "Noise cancelling"
            else -> "Noise control"
        }

        fun batteryText(s: BudsState): String = listOf("L", "R", "Case").mapIndexedNotNull { i, label ->
            s.battery[i]?.let { "$label ${it.level}%" + if (it.charging) " ⚡" else "" }
        }.joinToString("  ·  ").ifEmpty { "Connected" }
    }
}

/** Starts the service after a reboot or an app update, so it keeps running without opening the app. */
class BootReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action == Intent.ACTION_BOOT_COMPLETED || intent.action == Intent.ACTION_MY_PACKAGE_REPLACED) {
            BudsApp.of(context).startBackground()
        }
    }
}
