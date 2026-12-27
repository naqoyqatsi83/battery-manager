package app.batterymanager

/** What the app and the program tell each other at the start of a connection, "<words> <release>", so that both notice when one of them is older. */
class Version private constructor(private val release: List<Int>, private val words: Int) : Comparable<Version> {
    // the numbers, not the text: 0.10.0 is newer than 0.9.0
    override fun compareTo(other: Version) =
        (release + words).zip(other.release + other.words).map { (a, b) -> a.compareTo(b) }.firstOrNull { it != 0 } ?: 0

    companion object {
        /** Goes up when one side says something new that the other one has to understand. The same number is in core/src/pair.rs. */
        const val WORDS = 1

        /** Null if it makes no sense. A build between two releases, "0.6.1-test.250", counts like the release before it. */
        fun of(text: String): Version? {
            val (words, release) = text.trim().split(' ').takeIf { it.size == 2 } ?: return null
            val numbers = release.substringBefore('-').split('.').map { it.toIntOrNull() ?: return null }
            return if (numbers.size != 3 || numbers.any { it < 0 }) null else Version(numbers, words.toIntOrNull() ?: return null)
        }
    }
}
