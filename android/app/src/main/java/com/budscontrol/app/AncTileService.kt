package com.budscontrol.app

import android.app.PendingIntent
import android.content.Intent
import android.graphics.drawable.Icon
import android.service.quicksettings.Tile
import android.service.quicksettings.TileService
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch

/** Quick-settings tile: shows the noise mode and steps through it on tap. */
class AncTileService : TileService() {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)
    private var watch: Job? = null
    private val app get() = BudsApp.of(this)

    override fun onStartListening() {
        super.onStartListening()
        if (!app.link.running) app.startBackground() else app.link.refreshControls()
        watch?.cancel()
        watch = scope.launch { app.link.state.collect { render(it) } }
    }

    override fun onStopListening() {
        watch?.cancel()
        watch = null
        super.onStopListening()
    }

    override fun onClick() {
        super.onClick()
        if (app.link.state.value.link == Link.Connected) {
            app.link.cycleAnc()
            return
        }
        // Not connected: try to connect, and open the app if that needs the user.
        if (app.link.running) app.link.connectNow()
        else if (!app.startBackground()) {
            val open = PendingIntent.getActivity(
                this, 0, Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
                PendingIntent.FLAG_IMMUTABLE,
            )
            startActivityAndCollapse(open)
        }
    }

    override fun onDestroy() {
        scope.cancel()
        super.onDestroy()
    }

    private fun render(s: BudsState) {
        val tile = qsTile ?: return
        val connected = s.link == Link.Connected
        tile.label = "Noise control"
        tile.subtitle = if (connected) when (s.anc) {
            Protocol.Anc.TRANSPARENCY -> "Transparency"
            Protocol.Anc.ON -> "Noise cancelling"
            else -> "Off"
        } else "Not connected"
        tile.state = when {
            !connected -> Tile.STATE_INACTIVE
            s.anc == Protocol.Anc.OFF -> Tile.STATE_INACTIVE
            else -> Tile.STATE_ACTIVE
        }
        tile.icon = Icon.createWithResource(this, R.drawable.ic_launcher_fg)
        tile.updateTile()
    }
}
