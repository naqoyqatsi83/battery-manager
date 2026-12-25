package app.batterymanager

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent

/** What the app says while it is closed. Three channels, so that each can be made loud or silent in the phone's settings. */
object Notices {
    const val LISTENING = 1
    private const val ASK = 2
    private const val READY = 3

    private fun manager(c: Context) = c.getSystemService(NotificationManager::class.java).apply {
        createNotificationChannels(listOf(
            NotificationChannel("ask", "New battery in the charger", NotificationManager.IMPORTANCE_HIGH).apply { description = "Asks to scan the charger when nobody knows what is in it" },
            // silent: a charge may end in the middle of the night
            NotificationChannel("ready", "Everything is charged", NotificationManager.IMPORTANCE_LOW),
            NotificationChannel("listening", "Connection to the computer", NotificationManager.IMPORTANCE_MIN).apply { setShowBadge(false) },
        ))
    }

    private fun open(c: Context, scan: Boolean) = PendingIntent.getActivity(
        c, if (scan) 1 else 0,
        Intent(c, MainActivity::class.java).setAction(if (scan) MainActivity.SCAN else Intent.ACTION_MAIN).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
        PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )

    private fun build(c: Context, channel: String, title: String, text: String, scan: Boolean) =
        Notification.Builder(c, channel).setSmallIcon(R.drawable.ic_notice).setContentTitle(title).setContentText(text)
            .setStyle(Notification.BigTextStyle().bigText(text)).setContentIntent(open(c, scan)).setAutoCancel(true)

    /** The computer repeats itself after every reconnect; the same key is not news. */
    private fun news(c: Context, name: String, key: String): Boolean {
        val p = c.getSharedPreferences("notices", Context.MODE_PRIVATE)
        return (p.getString(name, null) != key).also { if (it) p.edit().putString(name, key).apply() }
    }

    fun ask(c: Context, key: String, slots: List<String>) {
        if (!news(c, "ask", key)) return
        val where = question(slots)
        manager(c).notify(ASK, build(c, "ask", where, "Tap to scan the charger.", true).build())
    }

    fun question(slots: List<String>) = when (slots.size) {
        0 -> "Something changed in the charger"
        1 -> "Which battery is in slot ${slots[0]}?"
        else -> "Which batteries are in slots ${slots.dropLast(1).joinToString()} and ${slots.last()}?"
    }

    fun clear(c: Context) = manager(c).cancel(ASK)

    fun ready(c: Context, key: String, text: String) {
        if (news(c, "ready", key)) manager(c).notify(READY, build(c, "ready", "The charger is ready", text, false).build())
    }

    fun listening(c: Context, text: String): Notification {
        manager(c)
        return build(c, "listening", text, "Asks you to scan when something changes in the charger.", false).setAutoCancel(false).setOngoing(true).build()
    }

    fun update(c: Context, n: Notification) = manager(c).notify(LISTENING, n)
}
