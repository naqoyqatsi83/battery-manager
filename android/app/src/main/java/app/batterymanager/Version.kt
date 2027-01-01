package app.batterymanager

/** What the app and the program tell each other at the start of a connection, "<words> <release>", so that both notice when one of them is older. */
class Version private constructor(private val release: List<Int>, val words: Int) : Comparable<Version> {
    // the numbers, not the text: 0.10.0 is newer than 0.9.0
    override fun compareTo(other: Version) =
        (release + words).zip(other.release + other.words).map { (a, b) -> a.compareTo(b) }.firstOrNull { it != 0 } ?: 0

    private val name = release.joinToString(".")

    companion object {
        private const val PAGE = "https://github.com/naqoyqatsi83/battery-manager/releases"

        /** The computer has heard of this release, "0.9.0". Its number and its page if it is newer than this app; only numbers can get into the address. */
        fun newer(told: String, own: String): Pair<String, String>? {
            val (there, here) = (of("0 $told") ?: return null) to (of("0 $own") ?: return null)
            return if ('-' in told || there <= here) null else there.name to "$PAGE/tag/v${there.name}"
        }

        /** Goes up when one side says something new that the other one has to understand. The same number is in core/src/pair.rs. */
        const val WORDS = 5

        /** Null if it makes no sense. A build between two releases, "0.6.1-test.250", counts like the release before it. */
        fun of(text: String): Version? {
            val (words, release) = text.trim().split(' ').takeIf { it.size == 2 } ?: return null
            val numbers = release.substringBefore('-').split('.').map { it.toIntOrNull() ?: return null }
            return if (numbers.size != 3 || numbers.any { it < 0 }) null else Version(numbers, words.toIntOrNull() ?: return null)
        }
    }
}
