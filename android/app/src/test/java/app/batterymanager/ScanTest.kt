package app.batterymanager

import org.junit.Assert.assertEquals
import org.junit.Test

class ScanTest {
    private fun picture(vararg s: Pair<Int, Float>, y: Float = .5f) = s.map { Sticker(it.first, it.second, y) }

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

    @Test fun sideways() {
        val s = Scan()
        repeat(9) { s.add(listOf(Sticker(1, .50f, .2f), Sticker(2, .48f, .5f), Sticker(3, .52f, .8f)), it * 50L) }
        assertEquals(true to emptyList<Int>(), s.sideways to s.best)
    }

    @Test fun onlyBatteryNumbers() = assertEquals(listOf(4602, null, null, null), listOf("4602", "0012", "12345", "http://x").map(Scan::number))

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
