package com.budscontrol.app

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.widget.RemoteViews

/** Home-screen widget: battery and noise mode; tap the mode to switch it, tap elsewhere to open the app. */
class BudsWidget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        render(context, BudsApp.of(context).link.state.value, manager, ids)
        BudsApp.of(context).startBackground()
    }

    companion object {
        fun update(context: Context, s: BudsState) {
            val manager = AppWidgetManager.getInstance(context)
            val ids = manager.getAppWidgetIds(ComponentName(context, BudsWidget::class.java))
            if (ids.isNotEmpty()) render(context, s, manager, ids)
        }

        private fun render(context: Context, s: BudsState, manager: AppWidgetManager, ids: IntArray) {
            val connected = s.link == Link.Connected
            val views = RemoteViews(context.packageName, R.layout.widget_buds).apply {
                setTextViewText(R.id.widget_name, s.name.ifEmpty { "realme Buds" })
                setTextViewText(
                    R.id.widget_battery,
                    if (connected) BudsService.batteryText(s) else "Not connected",
                )
                setTextViewText(
                    R.id.widget_mode,
                    if (connected) BudsService.ancLabel(s.anc) else "Tap to connect",
                )
                val open = PendingIntent.getActivity(
                    context, 0, Intent(context, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE,
                )
                setOnClickPendingIntent(R.id.widget_root, open)
                val cycle = PendingIntent.getActivity(
                    context, 1,
                    Intent(Intent.ACTION_VIEW, Commands.uri("anc/cycle"), context, CommandActivity::class.java),
                    PendingIntent.FLAG_IMMUTABLE,
                )
                setOnClickPendingIntent(R.id.widget_mode, if (connected) cycle else open)
            }
            manager.updateAppWidget(ids, views)
        }
    }
}
