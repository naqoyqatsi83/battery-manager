package app.batterymanager

import org.json.JSONException
import org.json.JSONObject
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.floor
import kotlin.math.log10
import kotlin.math.pow

/** The curves of one charge, or of a part of it, with as many points as the computer has chosen. Times are seconds since its start. */
class Curve private constructor(j: JSONObject) {
    private fun numbers(j: JSONObject, name: String, by: Float) = j.getJSONArray(name).let { a -> FloatArray(a.length()) { a.getInt(it) / by } }

    /** Of the charge: with another battery in the slot it is another one. */
    val id: String = j.getString("id")
    /** So long ago it began. Not the time: the computer's clock can be a different one. */
    val ago = j.getLong("ago")
    /** How long the whole charge is. */
    val end = j.getInt("end").toFloat()
    val whole = j.isNull("view")
    /** What was asked for. The first point can be a little later than that. */
    private val asked = if (whole) null else j.getJSONArray("view").let { View(it.getDouble(0).toFloat(), it.getDouble(1).toFloat()) }
    val at = numbers(j, "at", 1f)
    val volts = numbers(j, "v", 1000f)
    val amps = numbers(j, "a", 1000f)
    val charged = numbers(j, "in", 1f)
    val discharged = numbers(j, "out", 1f)
    private val flow: String = j.getString("flow")
    /** So many points at the start belong to an empty battery. They would make the rest of the voltage flat. */
    val skip = j.getInt("skip")

    init {
        require(at.size > 1 && listOf(volts, amps, charged, discharged).all { it.size == at.size } && flow.length == at.size && skip in 0..at.size - 2)
    }

    enum class Ink { BLUE, ORANGE, GREEN }
    /** The same as in the window: into the battery, out of it, and green after the end. Empty after DISCHARGE isn't green. */
    fun ink(i: Int) = when (flow[i]) { 'o', 'e' -> Ink.ORANGE; 'r' -> Ink.GREEN; else -> Ink.BLUE }
    fun word(i: Int) = when (flow[i]) { 'i' -> "charging"; 'o' -> "discharging"; 'r' -> "ready"; 'e' -> "empty"; else -> "" }

    /** Are there points for all of this part? */
    fun has(view: View) = asked == null || asked.from <= view.from + 1 && asked.to >= view.to - 1

    fun nearest(second: Float): Int = at.indices.minBy { abs(at[it] - second) }

    /** The points to draw for this part: one more at both ends, so that the line doesn't end before the edge. */
    fun points(view: View): IntRange {
        val first = at.indexOfFirst { it >= view.from }.let { if (it < 0) at.size - 1 else it }
        val last = at.indexOfLast { it <= view.to }.coerceAtLeast(0)
        return maxOf(first - 1, 0)..minOf(maxOf(last, first) + 1, at.size - 1)
    }

    /** The part that is in view, in seconds. */
    data class View(val from: Float, val to: Float) {
        /** Closer (`factor` above 1) or farther around this second, then moved. Null: all of it. */
        fun zoom(factor: Float, around: Float, move: Float, end: Float): View? {
            val size = ((to - from) / factor).coerceIn(minOf(SHORTEST, end), end)
            if (size >= end * .999f) return null
            val start = (around - (around - from) * size / (to - from) + move).coerceIn(0f, end - size)
            return View(start, start + size)
        }
    }

    companion object {
        private const val SHORTEST = 30f
        private val STEPS = listOf(10, 30, 60, 300, 900, 1800, 3600, 7200, 14400, 43200, 86400)

        /** Null: there is none, or it makes no sense. */
        fun read(text: String): Curve? = try { Curve(JSONObject(text)) } catch (_: JSONException) { null } catch (_: IllegalArgumentException) { null }

        /** "1:05 h", and closely "0:01:30". */
        fun time(second: Float): String {
            val s = Math.round(second)
            return if (s % 60 == 0) "%d:%02d h".format(s / 3600, s / 60 % 60) else "%d:%02d:%02d".format(s / 3600, s / 60 % 60, s % 60)
        }

        /** Round times for the grid, not more than `most`. */
        fun times(view: View, most: Int): List<Float> {
            val step = (STEPS.firstOrNull { (view.to - view.from) / it <= most } ?: (ceil((view.to - view.from) / most / 86400) * 86400).toInt()).toFloat()
            return (ceil(view.from / step).toInt()..floor(view.to / step).toInt()).map { it * step }
        }

        /** Round values for the grid: about four of them, and the digits they need. */
        fun values(low: Float, high: Float): Pair<List<Float>, Int> {
            if (high <= low) return listOf(low) to 2
            val rough = (high - low) / 4.0
            val ten = 10.0.pow(floor(log10(rough)))
            val step = ten * listOf(1.0, 2.0, 5.0, 10.0).first { it * ten >= rough * .999 }
            val digits = maxOf(0, -floor(log10(step) + 1e-9).toInt())
            return (ceil(low / step - 1e-6).toInt()..floor(high / step + 1e-6).toInt()).map { (it * step).toFloat() } to digits
        }
    }
}
