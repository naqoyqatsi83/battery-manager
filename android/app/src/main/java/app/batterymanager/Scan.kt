package app.batterymanager

import kotlin.math.hypot

/**
 * A sticker as the camera sees it: the battery's number, the middle of its code in widths of the picture, and which way the
 * code points (its upper edge, from left to right). Stickers are put on with the number towards the plus pole.
 */
data class Sticker(val number: Int, val x: Float, val y: Float, val plusX: Float = 1f, val plusY: Float = 0f)

/**
 * Collects the stickers over several pictures: one is blurred or in a reflection, the next one isn't. The phone moves in
 * the meantime, so a sticker that is missing in a picture moves along with the ones that are in it.
 */
class Scan(private val keepMs: Long = 1500) {
    private class Seen(val s: Sticker, val at: Long)
    private val seen = HashMap<Int, Seen>()
    private var last = emptyList<Int>()
    private var same = 0

    private var turned = false

    /** What to show right now, slot 1 first. */
    var live = emptyList<Sticker>(); private set
    /** The most complete row so far that stayed the same for a few pictures. It outlives moving the phone away. */
    var best = emptyList<Int>(); private set
    /** The stickers disagree about where plus is: the order may be the wrong way round. */
    var unsure = false; private set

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
        live = inOrder(all)
        if (found.isEmpty()) return
        val row = live.map { it.number }
        same = if (row == last) same + 1 else 1
        last = row
        if (same >= STEADY && row.size >= best.size) best = row
    }

    /**
     * In the charger every plus pole points to the same side, and seen from there slot 1 is always at the same end: with plus
     * on the right, slot 1 is at the bottom. So the direction of the codes gives the order, however the phone is held. A
     * single sticker the wrong way round is outvoted.
     */
    private fun inOrder(all: List<Sticker>): List<Sticker> {
        fun length(s: Sticker) = hypot(s.plusX, s.plusY).coerceAtLeast(1e-6f)
        val px = all.map { it.plusX / length(it) }.sum(); val py = all.map { it.plusY / length(it) }.sum()
        unsure = all.size > 1 && hypot(px, py) < all.size * .3f
        val sign = if (turned) -1 else 1
        return all.sortedBy { sign * (it.x * py - it.y * px) }
    }

    /** "Other way round", for this scan only. */
    @Synchronized fun turn() {
        turned = !turned
        live = live.reversed(); best = best.reversed()
        last = emptyList(); same = 0
    }

    companion object {
        const val STEADY = 4

        /** 1 to 9999, or null: other codes may lie around. */
        fun number(code: String): Int? = if (Regex("[1-9][0-9]{0,3}").matches(code)) code.toInt() else null

        /** What to say about a code without a battery's number: somebody may have printed the stickers with another program. Null: it has one. */
        fun other(code: String): String? =
            if (number(code) != null || code.isBlank()) null else "This code says \"${code.trim().take(30)}\". A battery's sticker has only its number, 1 to 9999."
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
