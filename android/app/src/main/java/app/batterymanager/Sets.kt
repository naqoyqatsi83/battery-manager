package app.batterymanager

import kotlin.math.ceil
import kotlin.math.roundToInt

/** Batteries that go together, the strongest first. `low` and `high`: what the weakest and the strongest one hold, in mAh. */
class Fit(val all: List<Battery>, val low: Double, val high: Double) {
    val sameKind = all.all { it.kind == all[0].kind }
    /** That counts in a device, not the percent of the label. */
    val apart = 1 - low / high
    /** Small differences say nothing: they are smaller than those between two measurements. */
    val rank = ceil(apart / .05).toInt() + if (sameKind) 0 else 1
}

/** Which batteries fit together. The same as in the window (sets.rs), with the same tests. */
object Sets {
    /** How far the weakest one may be below the strongest one. */
    const val GOOD = .10
    const val FAIR = .15
    /** More would only be a long list. */
    private const val MOST = 6

    /** How many of a size are measured and free, measured and used in something, and not measured. */
    data class Left(val free: Int, val used: Int, val unknown: Int)

    /** Can it be measured, and is it still there? */
    private fun possible(b: Battery, size: String) = !b.retired && b.size == size && b.state != null

    /** The voltage has to be the same. "NiMH, ready to use" is still NiMH. */
    private fun chemistry(b: Battery) = b.tech.split(' ', ',')[0]

    fun left(all: List<Battery>, size: String): Left {
        val (known, unknown) = all.filter { possible(it, size) }.partition { it.mah != null }
        val used = known.count { it.place.isNotEmpty() }
        return Left(known.size - used, used, unknown.size)
    }

    /** The size with the most batteries that are measured and free. */
    fun usual(all: List<Battery>) = SIZES.maxBy { left(all, it).free }

    /** The best first, and no battery twice. If nothing fits, only the one that is the least bad. */
    fun find(all: List<Battery>, size: String, count: Int, used: Boolean): List<Fit> {
        if (count < 2) return emptyList()
        val some = all.filter { possible(it, size) && (used || it.place.isEmpty()) }
            .mapNotNull { b -> b.mah?.takeIf { it > 0 }?.let { b to it } }
            .sortedWith(compareByDescending<Pair<Battery, Double>> { it.second }.thenBy { it.first.no })
        // the best ones are always next to each other: among all of one chemistry, and among those of one type
        val groups = some.groupBy { chemistry(it.first) }.values + some.groupBy { it.first.kind }.values
        val fits = groups.flatMap { it.windowed(count) }.map { w -> Fit(w.map { it.first }, w.last().second, w.first().second) }
            // of those that fit as well, the strongest; the numbers only so that it is always the same order
            .sortedWith(compareBy<Fit>({ it.apart > FAIR }, { it.rank }, { -it.low.roundToInt() }, { it.apart }).thenBy { f -> f.all.joinToString { it.id } })
        val taken = HashSet<String>()
        val best = ArrayList<Fit>()
        for (f in fits) {
            if (best.size == MOST || f.apart > FAIR && best.isNotEmpty()) break
            if (f.all.none { it.id in taken }) { best += f; f.all.forEach { taken += it.id } }
        }
        return best
    }
}
