package app.batterymanager

import kotlin.math.cos
import kotlin.math.sin
import org.junit.Assert.assertEquals
import org.junit.Test

class ScanTest {
    private fun picture(vararg s: Pair<Int, Float>, y: Float = .5f) = s.map { Sticker(it.first, it.second, y, 0f, 1f) }

    @Test fun severalPicturesOfAMovingPhone() {
        val s = Scan()
        // the phone moves left all the time, and no picture shows all three. Without the correction 4602 would end up on the right
        for (n in 0..7) {
            val m = n * .2f
            s.add(if (n % 2 == 0) picture(4602 to .1f + m, 4603 to .3f + m) else picture(4603 to .3f + m, 4604 to .5f + m), n * 100L)
        }
        assertEquals(listOf(4602, 4603, 4604), s.best)
    }

    @Test fun theResultStaysWhenThePhoneIsPutDown() {
        val s = Scan()
        repeat(Scan.STEADY) { s.add(picture(1 to .2f, 2 to .4f, 3 to .6f), it * 50L) }
        repeat(9) { s.add(picture(2 to .4f + it * .1f), 2000L + it * 50) }
        s.add(emptyList(), 9000)
        assertEquals(listOf(1, 2, 3), s.best)
        assertEquals(emptyList<Sticker>(), s.live)
    }

    @Test fun oneQuickLookIsNotEnough() {
        val s = Scan()
        s.add(picture(1 to .2f, 2 to .4f), 0)
        assertEquals(emptyList<Int>(), s.best)
    }

    // the first real picture: plus on the right, slot 1 at the bottom, slot 2 empty
    private val real = listOf(Sticker(4602, .55f, .69f), Sticker(4604, .53f, 1.01f), Sticker(4603, .51f, 1.63f))

    private fun best(picture: List<Sticker>) = Scan().also { s -> repeat(Scan.STEADY) { s.add(picture, it * 50L) } }

    @Test fun anyWayToHoldThePhone() {
        for (deg in 0 until 360 step 15) {
            val c = cos(Math.toRadians(deg.toDouble())).toFloat(); val s = sin(Math.toRadians(deg.toDouble())).toFloat()
            val picture = real.map { Sticker(it.number, it.x * c - it.y * s, it.x * s + it.y * c, c, s) }
            assertEquals("$deg degrees", listOf(4603, 4604, 4602), best(picture).best)
        }
    }

    @Test fun oneStickerTheWrongWayRoundIsOutvoted() {
        val s = best(real.map { if (it.number == 4604) it.copy(plusX = -1f) else it })
        assertEquals(listOf(4603, 4604, 4602) to false, s.best to s.unsure)
    }

    @Test fun stickersThatDisagreeAreReported() = assertEquals(true, best(real.take(2).mapIndexed { i, s -> s.copy(plusX = if (i == 0) 1f else -1f) }).unsure)

    @Test fun otherWayRound() {
        val s = best(real); s.turn()
        assertEquals(listOf(4602, 4604, 4603), s.best)
        repeat(9) { s.add(real, 500L + it * 50) }
        assertEquals(listOf(4602, 4604, 4603), s.best)
    }

    @Test fun questions() = assertEquals(
        listOf("Which battery is in slot 2?", "Which batteries are in slots 1, 2 and A?"),
        listOf(listOf("2"), listOf("1", "2", "A")).map(Notices::question),
    )

    @Test fun onlyBatteryNumbers() = assertEquals(listOf(4602, null, null, null), listOf("4602", "0012", "12345", "http://x").map(Scan::number))

    @Test fun aCodeWithSomethingElseIsExplained() {
        assertEquals(listOf(null, null), listOf("4602", " ").map(Scan::other))
        assertEquals("This code says \"Nr. 12\". A battery's sticker has only its number, 1 to 9999.", Scan.other("Nr. 12"))
    }

    @Test fun notesStayUntilTheComputerHasThem() {
        var store = ""
        val n = Notes({ store }, { store = it })
        n.add(1000, listOf(4602, 4603)); n.add(1000, listOf(7))
        assertEquals("notes\n10001 1000 4602 4603\n10002 1000 7", n.command("notes"))
        assertEquals("ok", n.command("got 10001"))
        assertEquals(1, n.waiting())
        assertEquals(null, n.command("something else"))
        assertEquals("ok", n.command("got 10002"))
        assertEquals("notes", n.command("notes"))
    }
}
