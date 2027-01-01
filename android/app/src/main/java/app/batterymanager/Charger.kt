package app.batterymanager

import org.json.JSONException
import org.json.JSONObject

internal fun JSONObject.text(name: String) = if (isNull(name)) "" else optString(name)

/** One slot as the computer shows it. It does all the calculating, so that both always say the same. */
class Slot(j: JSONObject) {
    val slot = j.text("slot")
    /** Of the battery and of its charge, to ask the computer about them. Empty: nobody knows yet which battery it is, or an older version. */
    val id = j.text("id")
    val charge = j.text("charge")
    val empty = j.isNull("word")
    /** Null: nobody knows yet which battery it is. */
    val no = if (j.isNull("no")) null else j.optInt("no")
    val name = j.text("name")
    val place = j.text("place")
    /** What to draw. Versions before don't say it, and nobody may know the battery: then what fits into the slot. */
    val size = j.text("size").ifEmpty { if (slot >= "A") "9V" else "AA" }
    /** "950 mAh on the label; held 717 mAh, 26 Dec 2026". Versions before don't say it. */
    val label = j.text("label")
    /** How full, 0 to 100. */
    val level = j.optInt("level").coerceIn(0, 100)
    val color = j.text("color")
    val word = j.text("word")
    private val next = j.text("next")
    /** It has finished: `next` is its result. Versions before don't say it. */
    private val done = j.optBoolean("done")
    val program = j.text("program")
    val mah = j.optInt("mah")
    val time = j.text("time")
    val volts = j.text("volts")
    val amps = j.text("amps")
    val fast = j.optBoolean("fast")
    /** Why fast isn't good, and what is better. Versions before don't say it. */
    val tip = j.text("tip")
    val warn = j.text("warn")
    val danger = j.optBoolean("danger")

    /** What comes next was calculated for then, so it goes when it is old. A result stays. */
    fun next(live: Boolean) = if (live || done) next else ""

    /** "1.21 V, 0.13 A, CYCLE, 1:08 h"; no voltage when the charger isn't heard. */
    fun numbers() = listOfNotNull(
        volts.ifEmpty { null }?.let { "$it V" }, amps.ifEmpty { null }?.let { "$it A" },
        program.takeIf { it.isNotEmpty() && it != "Charge" }?.uppercase(), time.ifEmpty { null },
    ).joinToString()
}

/** The charger as one computer has told it. `heard`: when that computer heard it last, by the phone's clock; null: never. */
class Charger(val slots: List<Slot>, val fresh: Boolean, val heard: Long?) {
    companion object {
        fun read(text: String, now: Long): Charger? = try {
            val j = JSONObject(text)
            val all = j.getJSONArray("slots")
            Charger((0 until all.length()).map { Slot(all.getJSONObject(it)) }, j.optBoolean("fresh"), if (j.isNull("ago")) null else now - j.optLong("ago") * 1000)
        } catch (_: JSONException) { null }
    }
}

/** What the computers have told about their chargers, kept for the time when they are gone: "<id> <received> <text>". */
class Chargers(private val load: () -> String, private val save: (String) -> Unit) {
    private class Told(val at: Long, val text: String, val charger: Charger)
    /** `live`: this is how it is now. */
    class Shown(val id: String, val charger: Charger, val live: Boolean, val connected: Boolean) {
        /** What is old must not sound like now. `time`: when the charger was heard. */
        fun title(time: String): String {
            val empty = charger.slots.all { it.empty }
            return when {
                live -> if (empty) "Nothing in the charger" else "In the charger"
                empty -> "The charger was empty, $time"
                else -> "Last seen in the charger, $time"
            }
        }

        fun why() = when {
            live -> ""
            connected -> "The computer doesn't hear the charger now."
            else -> "The computer that saw this isn't connected."
        }
    }

    private val all = HashMap<String, Told>()

    init {
        load().lines().forEach {
            val w = it.split(' ', limit = 3)
            val at = w.getOrNull(1)?.toLongOrNull() ?: return@forEach
            put(w[0], w.getOrElse(2) { "" }, at)
        }
    }

    private fun put(id: String, text: String, at: Long) { Charger.read(text, at)?.let { all[id] = Told(at, text, it) } }

    @Synchronized fun got(id: String, text: String, now: Long) = put(id, text, now)
    @Synchronized fun remove(id: String) { all.remove(id); keep() }
    @Synchronized fun keep() = save(all.entries.joinToString("\n") { (id, t) -> "$id ${t.at} ${t.text}" })

    /** The one that hears its charger now, or else the one that heard it last. A computer without a charger has nothing to show. */
    @Synchronized fun best(connected: Set<String>, now: Long): Shown? = all
        .filter { it.value.charger.heard != null }
        .map { (id, t) -> Shown(id, t.charger, id in connected && t.charger.fresh && now - t.at < QUIET, id in connected) }
        .maxWithOrNull(compareBy<Shown>({ it.live }, { it.charger.heard }))

    private companion object {
        /** The computer sends every two seconds. */
        const val QUIET = 15_000L
    }
}
