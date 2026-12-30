package app.batterymanager

/** Once a month at most: which batteries should be measured again. It never wakes the phone, it uses the moments when a computer is there. */
object Reminder {
    private const val MONTH = 30 * DateUnits.DAY
    /** More numbers would only fill the screen. */
    private const val MOST = 10
    /** Those that are due in the next two weeks are told, too: batteries are often measured in one go, and the next reminder is far away. */
    const val AHEAD = 14

    /** Was the last one long enough ago? `last` 0: never. A clock that was wrong doesn't silence it forever. */
    fun time(last: Long, now: Long) = now - last >= MONTH || last > now

    /** The list is from before: the batteries can have been measured in the meantime. */
    fun old(list: Long, now: Long) = now - list >= DateUnits.DAY || list > now

    /** Title and text, or null if there is nothing to tell. Those that wait for the longest time first. */
    fun text(all: List<Battery>, now: Long): Pair<String, String>? {
        val due = all.filter { it.due(now) }.sortedBy { it.left(now) }
        if (due.isEmpty()) return null
        val more = due.size - MOST
        val numbers = due.take(MOST).joinToString { it.no.toString() } + if (more > 0) " and $more more" else ""
        val soon = all.count { b -> b.left(now).let { it != null && it in 1..AHEAD } }
        val title = if (due.size == 1) "A battery should be measured again" else "${due.size} batteries should be measured again"
        val text = if (soon > 0) "$numbers now, and $soon more in the next two weeks" else numbers
        return title to "$text. A new CYCLE tells how good ${if (due.size + soon == 1) "it is" else "they are"}."
    }
}
