package app.batterymanager

/** How good a battery is. The words are those of the window. */
enum class Health(val word: String, val ink: String, val limits: String) {
    GOOD("good", "green", "80 % and more"),
    WEAK("weak", "orange", "60 to 80 %"),
    WORN("worn out", "red", "less than 60 %"),
    UNKNOWN("not measured", "", ""),
}

/** The batteries of one type. `parts`: what the measured ones hold in percent of the label, the worst first. */
class Kind(val name: String, val about: String, val key: String, val count: Int, val parts: List<Double>, val possible: Boolean) {
    /** Half of them are better, half are worse: a single bad one changes little. */
    val middle = if (parts.isEmpty()) null else (parts[(parts.size - 1) / 2] + parts[parts.size / 2]) / 2
}

/** A part of a cake. `place`: which color it has, null for the others. */
class Slice(val name: String, val count: Int, val place: Int?)

/** All batteries together, counted as in the window: without the retired ones, and Li-ion batteries have no health. */
class Fleet(all: List<Battery>) {
    private val used = all.filter { !it.retired }
    val count = used.size
    val retired = all.size - count
    val health = Health.entries.associateWith { h -> used.count { it.state == h } }
    val possible = health.values.sum()
    val measured = possible - health.getValue(Health.UNKNOWN)
    /** Measured, but so long ago that it is due again. */
    val again = used.count { it.due() }

    /** The same size has always the same color. */
    val sizes = SIZES.mapIndexedNotNull { i, s -> used.count { it.size == s }.takeIf { it > 0 }?.let { Slice(s, it, i) } }

    /** The largest first. If there are more than colors, the smallest ones share the last part. */
    val vendors: List<Slice>
    /** What is in the part of the others. */
    val others: List<String>
    val small: Set<String>

    /** The best first, those that nobody has measured at the end. */
    val kinds = used.groupBy { it.kind }.map { (key, some) ->
        val b = some[0]
        Kind(b.name, "${b.size}, ${b.rated} mAh", key, some.size, some.mapNotNull { it.part }.sorted(), some.any { it.state != null })
    }.sortedWith(compareByDescending<Kind> { it.middle ?: -1.0 }.thenBy { it.key.lowercase() })

    /** For every size the best first. */
    val wall = SIZES.mapNotNull { s ->
        used.filter { it.size == s }.sortedWith(compareByDescending<Battery> { it.part ?: -1.0 }.thenBy { it.no }).takeIf { it.isNotEmpty() }?.let { s to it }
    }

    init {
        val sorted = used.groupingBy { it.vendor }.eachCount().toList().sortedWith(compareByDescending<Pair<String, Int>> { it.second }.thenBy { it.first })
        val own = if (sorted.size > COLORS) COLORS - 1 else sorted.size
        val rest = sorted.drop(own)
        vendors = sorted.take(own).mapIndexed { i, (name, n) -> Slice(name, n, i) } + if (rest.isEmpty()) emptyList() else listOf(Slice("others", rest.sumOf { it.second }, null))
        others = rest.map { (name, n) -> "$name $n" }
        small = rest.map { it.first }.toSet()
    }

    companion object {
        const val COLORS = 5

        /** Rounded down, as in the window: 59.9 % is not yet the 60 % where the color changes. */
        fun percent(x: Double) = "${x.toInt()} %"

        fun share(n: Int, of: Int) = if (of == 0) "-" else percent(n * 100.0 / of)

        /** Which part of a cake is there, `at` from 0 (the top) clockwise to 1. */
        fun under(slices: List<Slice>, at: Float): Slice? {
            val total = slices.sumOf { it.count }
            var end = 0
            return slices.firstOrNull { end += it.count; at * total < end }
        }
    }
}
