package app.batterymanager

/** A sticker as the camera sees it: the battery's number and the middle of its code, both in widths of the picture. */
data class Sticker(val number: Int, val x: Float, val y: Float)

/**
 * Collects the stickers over several pictures: one is blurred or in a reflection, the next one isn't. The phone moves in
 * the meantime, so a sticker that is missing in a picture moves along with the ones that are in it.
 */
class Scan(firstLeft: Boolean = true, firstBottom: Boolean = true, private val keepMs: Long = 1500) {
    private class Seen(val s: Sticker, val at: Long)
    private val seen = HashMap<Int, Seen>()
    private var last = emptyList<Int>()
    private var same = 0

    /** What to show right now. */
    var live = emptyList<Sticker>(); private set
    /** The most complete row so far that stayed the same for a few pictures. It outlives moving the phone away. */
    var best = emptyList<Int>(); private set
    /** The batteries are one above the other in the picture: the phone is held along the charger, so that all slots fit in. */
    var upright = false; private set
    /** Where slot 1 is, for each of the two ways to hold the phone. The picture can't tell, only the person. */
    var firstLeft = firstLeft; private set
    var firstBottom = firstBottom; private set

    @Synchronized fun add(found: List<Sticker>, now: Long) {
        if (found.isNotEmpty()) {
            val common = found.mapNotNull { f -> seen[f.number]?.let { f to it.s } }
            if (common.isEmpty()) seen.clear()          // nothing connects this picture to the ones before
            else {
                val dx = common.map { (f, s) -> f.x - s.x }.average().toFloat(); val dy = common.map { (f, s) -> f.y - s.y }.average().toFloat()
                seen.replaceAll { _, o -> Seen(o.s.copy(x = o.s.x + dx, y = o.s.y + dy), o.at) }
            }
            found.forEach { seen[it.number] = Seen(it, now) }
        }
        seen.values.removeAll { now - it.at > keepMs }
        val all = seen.values.map { it.s }
        if (all.size > 1) upright = all.maxOf { it.y } - all.minOf { it.y } > all.maxOf { it.x } - all.minOf { it.x }
        live = inOrder(all)
        if (found.isEmpty()) return
        val row = live.map { it.number }
        same = if (row == last) same + 1 else 1
        last = row
        if (same >= STEADY && row.size >= best.size) best = row
    }

    private fun inOrder(s: List<Sticker>) = if (upright) s.sortedBy { if (firstBottom) -it.y else it.y } else s.sortedBy { if (firstLeft) it.x else -it.x }

    /** "Other way round": slot 1 is at the other end. */
    @Synchronized fun turn() {
        if (upright) firstBottom = !firstBottom else firstLeft = !firstLeft
        live = inOrder(live); best = best.reversed()
        last = emptyList(); same = 0
    }

    companion object {
        const val STEADY = 4

        /** 1 to 9999, or null: other codes may lie around. */
        fun number(code: String): Int? = if (Regex("[1-9][0-9]{0,3}").matches(code)) code.toInt() else null
    }
}

/**
 * The scans the computer hasn't collected yet: "<id> <unix time> <number> <number> ...", from left to right. They stay
 * until the computer says it has them, so nothing is lost while it is off.
 */
class Notes(private val load: () -> String, private val save: (String) -> Unit) {
    private fun lines() = load().lines().filter { it.isNotBlank() }

    @Synchronized fun add(time: Long, numbers: List<Int>) {
        val id = (lines().maxOfOrNull { it.substringBefore(' ').toLong() } ?: 0).coerceAtLeast(time * 10) + 1      // never used twice
        save((lines() + "$id $time ${numbers.joinToString(" ")}").takeLast(500).joinToString("\n"))
    }

    @Synchronized fun waiting() = lines().size

    /** The computer's commands: "notes" asks for all, "got <id> ..." clears those. */
    @Synchronized fun command(text: String): String? = when {
        text == "notes" -> (listOf("notes") + lines().take(100)).joinToString("\n")
        text.startsWith("got ") -> { val ids = text.split(' ').drop(1).toSet(); save(lines().filter { it.substringBefore(' ') !in ids }.joinToString("\n")); "ok" }
        else -> null
    }
}
