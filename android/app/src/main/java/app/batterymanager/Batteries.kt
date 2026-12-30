package app.batterymanager

import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject

val SIZES = listOf("AA", "AAA", "C", "D", "9V")

object DateUnits { const val DAY = 86_400_000L }

/** One battery in the list, as the computer shows it. */
class Battery(val json: JSONObject) {
    val id: String = json.getString("id")
    val no = json.getInt("no")
    val name = json.text("name")
    val vendor = json.text("vendor")
    val size = json.text("size")
    val tech = json.text("tech")
    val place = json.text("place")
    val note = json.text("note")
    val retired = json.optBoolean("retired")
    /** "87 %", or empty: not measured yet. */
    val health = json.text("health")
    val color = json.text("color")
    val holds = json.text("holds")
    /** "slot 1, charging": only true while the computer is there. */
    val inside = json.text("in")
    val ink = json.text("ink")
    val rated = json.optInt("rated")
    /** Its type: the computer doesn't tell the id, but two types with the same words are the same for a person. */
    val kind = "$name, $size, $rated mAh"
    /** Null: this charger can't measure it. The computer has decided on the color. */
    val state = when {
        health.isEmpty() -> Health.UNKNOWN
        !health.endsWith("%") -> null
        else -> Health.entries.find { it.ink == color }
    }
    /** What it holds in mAh. Null: not measured, or it can't be. */
    val mah = if (state == null || state == Health.UNKNOWN) null else holds.substringBefore(' ').toDoubleOrNull()
    /** What it holds, in percent of the label: finer than `health`, to compare, but never another number. */
    val part = health.removeSuffix("%").trim().toIntOrNull()?.let { whole ->
        val mah = holds.substringBefore(' ').toDoubleOrNull()
        if (mah == null || rated <= 0) whole.toDouble() else (mah * 100 / rated).coerceIn(whole.toDouble(), whole + .99)
    }
    /** When the computer said it, in the time of the phone. */
    var since = 0L; internal set
    /** So many days until the next CYCLE; 0 or less: it is due, for so many days. Null: never measured, or it doesn't have to be. */
    fun left(now: Long = System.currentTimeMillis()): Int? {
        if (retired || !json.has("left") || json.isNull("left")) return null
        return json.optInt("left") - ((now - since) / DateUnits.DAY).toInt()
    }
    fun due(now: Long = System.currentTimeMillis()) = left(now).let { it != null && it <= 0 }
    /** Never measured, or due again. */
    val measure get() = !retired && (state == Health.UNKNOWN || due())
    private val all = listOf(name, size, tech, place, note).joinToString(" ").lowercase()

    /** The same as in the window: every word must fit, and a number is the beginning of the battery's number, or its label. */
    fun hit(find: String) = find.lowercase().split(' ').filter { it.isNotEmpty() }.all { w ->
        if (w.all { it in '0'..'9' }) no.toString().startsWith(w) || w == rated.toString() else w in all
    }
}

/** Which ones to show; null or empty: all. The same as in the window. `active`: without the retired ones; with a health they are never there. `others`: any of these vendors. `measure`: for the first time or again; with `soon` also those of the next two weeks. */
data class Filter(
    val sizes: Set<String> = emptySet(), val inside: Boolean = false, val vendor: String? = null, val tech: String? = null, val place: String? = null,
    val health: Health? = null, val kind: String? = null, val active: Boolean = false, val others: Set<String> = emptySet(), val measure: Boolean = false, val soon: Boolean = false,
) {
    val on get() = this != Filter()
    fun fits(b: Battery) = (sizes.isEmpty() || b.size in sizes) && (!inside || b.inside.isNotEmpty()) &&
        (vendor == null || b.vendor == vendor) && (tech == null || b.tech == tech) && (place == null || b.place == place) &&
        (health == null || !b.retired && b.state == health) && (kind == null || b.kind == kind) && (!active || !b.retired) &&
        (others.isEmpty() || b.vendor in others) && (!measure || b.measure || soon && b.left().let { it != null && it <= Reminder.AHEAD })

    fun size(s: String) = copy(sizes = if (s in sizes) sizes - s else sizes + s)

    /** Without what isn't there any more: nobody could switch it off. */
    fun among(c: Choices) = Filter(
        sizes intersect c.sizes.toSet(), inside && c.inside, vendor?.takeIf { it in c.vendors }, tech?.takeIf { it in c.techs }, place?.takeIf { it in c.places },
        health?.takeIf { it in c.healths }, kind?.takeIf { it in c.kinds }, active && c.retired, others intersect c.makers, measure && c.measure, soon && measure && c.measure,
    )
}

/** What there is to choose from. `now`: the computer is there, so it is known what is in the charger. */
class Choices(all: List<Battery>, now: Boolean) {
    private fun some(all: List<Battery>, of: (Battery) -> String) = all.map(of).filter { it.isNotEmpty() }.distinct().sorted()
    val sizes = SIZES.filter { s -> all.any { it.size == s } }
    val inside = now && all.any { it.inside.isNotEmpty() }
    val vendors = some(all) { it.vendor }
    /** Also the one without a name, that no menu can show. */
    val makers = all.map { it.vendor }.toSet()
    val techs = some(all) { it.tech }
    val places = some(all) { it.place }
    val healths = Health.entries.filter { h -> all.any { !it.retired && it.state == h } }
    val kinds = all.map { it.kind }.toSet()
    val retired = all.any { it.retired }
    val measure = all.any { it.measure }
}

/** The last list of batteries. It stays on the phone for when no computer is there. Which computer it is from is kept as its id. */
class Batteries(private val load: () -> String, private val save: (String) -> Unit) {
    var all = emptyList<Battery>(); private set
    /** When it came; 0: never. */
    var time = 0L; private set
    private var computer = ""
    /** It comes in parts. */
    private var from = ""
    private val parts = ArrayList<Battery>()

    init {
        try {
            val j = JSONObject(load())
            all = read(j.getJSONArray("all"))
            time = j.getLong("time")
            all.forEach { it.since = time }
            computer = j.getString("computer")
        } catch (_: JSONException) {}
    }

    private fun read(a: JSONArray) = (0 until a.length()).map { Battery(a.getJSONObject(it)) }

    /** The place where the next part begins, to ask for it. Null: that was all, or it made no sense. */
    @Synchronized fun got(id: String, text: String, now: Long): Int? {
        try {
            val j = JSONObject(text)
            val first = j.getInt("from")
            if (first == 0) { from = id; parts.clear() }
            // a part of something that was asked for earlier
            if (from != id || first != parts.size) return null
            val some = read(j.getJSONArray("all"))
            parts += some
            if (!j.isNull("next") && some.isNotEmpty()) return parts.size
        } catch (_: JSONException) { return null }
        all = parts.distinctBy { it.id }
        all.forEach { it.since = now }
        time = now; computer = id; from = ""
        save(JSONObject().put("time", time).put("computer", id).put("all", JSONArray(all.map { it.json })).toString())
        return null
    }

    @Synchronized fun remove(id: String) { if (computer == id) { all = emptyList(); time = 0; computer = ""; save("") } }
}

/** One battery with its charges, the newest first. */
class Details private constructor(j: JSONObject) {
    class Charge(j: JSONObject) {
        val id: String = j.getString("id")
        val time = j.text("when")
        /** "Cycle, slot 1, 3:35 h" */
        val how = listOf(j.text("program").ifEmpty { "Charge" }, "slot ${j.text("slot")}", j.text("time")).joinToString()
        val numbers = j.text("numbers")
        val held = j.text("held")
        val end = j.text("end")
        val color = j.text("color")
    }

    /** What it held, and how many seconds ago that was. */
    class Measured(val ago: Long, val mah: Int)

    val id: String = j.getString("id")
    val title = "Battery ${j.getInt("no")}"
    val name = j.text("name") + if (j.optBoolean("retired")) ", retired" else ""
    val health = j.text("health")
    val color = j.text("color")
    /** "good: holds 2210 mAh" */
    val result = listOf(j.text("word"), j.text("holds").let { if (it.isEmpty()) "" else "holds $it" }).filter { it.isNotEmpty() }.joinToString(": ")
    val facts = j.getJSONArray("facts").let { a -> (0 until a.length()).map { i -> a.getJSONArray(i).let { it.getString(0) to it.getString(1) } } }
    val charges = j.getJSONArray("charges").let { a -> (0 until a.length()).map { Charge(a.getJSONObject(it)) } }
    val rated = j.optInt("rated")
    /** The oldest first. Versions before don't say it. */
    val life = j.optJSONArray("life").let { a -> (0 until (a?.length() ?: 0)).map { i -> a!!.getJSONArray(i).let { Measured(it.getLong(0), it.getInt(1)) } } }
    /** So many older ones didn't fit. */
    val more = j.optInt("more")

    companion object {
        /** Null: there is no such battery, or it makes no sense. */
        fun read(text: String): Details? = try { Details(JSONObject(text)) } catch (_: JSONException) { null }
    }
}
