package app.batterymanager

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent

/** What the app says while it is closed. Several channels, so that each can be made loud or silent in the phone's settings. */
object Notices {
    const val LISTENING = 1
    private const val ASK = 2
    private const val READY = 3
    private const val STEP = 4
    private const val DUE = 5

    private fun manager(c: Context) = c.getSystemService(NotificationManager::class.java).apply {
        createNotificationChannels(listOf(
            NotificationChannel("ask", "New battery in the charger", NotificationManager.IMPORTANCE_HIGH).apply { description = "Asks to scan the charger when nobody knows what is in it" },
            // silent: a charge may end in the middle of the night
            NotificationChannel("ready", "Batteries are finished", NotificationManager.IMPORTANCE_LOW),
            // Android never lets an app make a channel louder, so this is another one
            NotificationChannel("ready-sound", "Batteries are finished, with sound", NotificationManager.IMPORTANCE_DEFAULT),
            // who switches this on wants to notice it, also on a watch: it buzzes, but makes no sound
            NotificationChannel("step", "Steps of a program", NotificationManager.IMPORTANCE_DEFAULT).apply { setSound(null, null); enableVibration(true) },
            // rare, and the battery can be hot: with sound, and it pops up
            NotificationChannel("full-loud", "Should be full, but still charging", NotificationManager.IMPORTANCE_HIGH).apply { enableVibration(true) },
            // it has time
            NotificationChannel("due", "Measure again", NotificationManager.IMPORTANCE_LOW).apply { description = "Once a month, when some batteries should be measured again" },
            NotificationChannel("listening", "Connection to the computer", NotificationManager.IMPORTANCE_MIN).apply { setShowBadge(false) },
        ))
    }

    /** `no`: a battery. Every one needs a number of its own here, or the last one would count for all. */
    private fun open(c: Context, action: String, no: Int = 0) = PendingIntent.getActivity(
        c, no,
        Intent(c, MainActivity::class.java).setAction(action).putExtra(MainActivity.NUMBER, no).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
        PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )

    private fun build(c: Context, channel: String, title: String, text: String, scan: Boolean) =
        Notification.Builder(c, channel).setSmallIcon(R.drawable.ic_notice).setContentTitle(title).setContentText(text)
            .setStyle(Notification.BigTextStyle().bigText(text)).setContentIntent(open(c, if (scan) MainActivity.SCAN else Intent.ACTION_MAIN)).setAutoCancel(true)

    /** The computer repeats itself after every reconnect; the same key is not news. */
    private fun news(c: Context, name: String, key: String): Boolean {
        val p = c.getSharedPreferences("notices", Context.MODE_PRIVATE)
        return (p.getString(name, null) != key).also { if (it) p.edit().putString(name, key).apply() }
    }

    fun ask(c: Context, from: String, key: String, slots: List<String>) {
        if (!news(c, "ask $from", key)) return
        val where = question(slots)
        manager(c).notify(ASK, build(c, "ask", where, "Tap to scan the charger.", true).build())
    }

    fun question(slots: List<String>) = when (slots.size) {
        0 -> "Something changed in the charger"
        1 -> "Which battery is in slot ${slots[0]}?"
        else -> "Which batteries are in slots ${slots.dropLast(1).joinToString()} and ${slots.last()}?"
    }

    fun clear(c: Context) = manager(c).cancel(ASK)

    fun ready(c: Context, from: String, key: String, text: String, show: Boolean, sound: Boolean) {
        if (news(c, "ready $from", key) && show) manager(c).notify(READY, build(c, channel(sound), "The charger is ready", text, false).build())
    }

    /** One or more batteries that have finished at about the same time. Earlier ones stay until they are wiped away. */
    fun done(c: Context, news: List<Pair<String, String>>, sound: Boolean) {
        val texts = news.map { it.second }
        // the steps before are over
        news.forEach { manager(c).cancel(it.first, STEP) }
        val title = if (texts.size == 1) "A battery is finished" else "${texts.size} batteries are finished"
        manager(c).notify("${System.currentTimeMillis()}", READY, build(c, channel(sound), title, texts.joinToString("\n"), false).about(c, texts.singleOrNull()).build())
    }

    /** From "<charge>:<step>" and the text. One for every battery: its next step replaces the last one, and buzzes again. */
    fun step(c: Context, news: List<Pair<String, String>>) = each(c, "step", news)

    /** It should be full already. Goes away with the battery's next step, like a step. */
    fun full(c: Context, news: List<Pair<String, String>>) = each(c, "full-loud", news)

    private fun each(c: Context, channel: String, news: List<Pair<String, String>>) =
        news.forEach { (key, text) -> parts(text).let { (title, what) -> manager(c).notify(key.substringBefore(':'), STEP, build(c, channel, title, what, false).about(c, text).build()) } }

    /** A tap opens the battery that it is about. */
    private fun Notification.Builder.about(c: Context, text: String?) = apply { text?.let(::number)?.let { setContentIntent(open(c, MainActivity.BATTERY, it)) } }

    fun number(text: String) = Regex("^Battery (\\d+) ").find(text)?.groupValues?.get(1)?.toIntOrNull()

    /** "Battery 15 in slot 1" and "Is charged, ...". */
    fun parts(text: String): Pair<String, String> {
        val title = Regex("^(Battery \\d+|The battery) in slot \\w+").find(text)?.value ?: return "In the charger" to text
        return title to text.removePrefix(title).trim().replaceFirstChar { it.uppercase() }
    }

    /** A tap shows them in the list. */
    fun due(c: Context, title: String, text: String) =
        manager(c).notify(DUE, build(c, "due", title, text, false).setContentIntent(open(c, MainActivity.DUE)).build())

    private fun channel(sound: Boolean) = if (sound) "ready-sound" else "ready"

    fun listening(c: Context, text: String): Notification {
        manager(c)
        return build(c, "listening", text, "Asks you to scan when something changes in the charger.", false).setAutoCancel(false).setOngoing(true).build()
    }

    fun update(c: Context, n: Notification) = manager(c).notify(LISTENING, n)
}
