package app.batterymanager

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class CurveTest {
    private fun text(view: String = "null", at: String = "0,60,120,3600", flow: String = "iiio", skip: Int = 1) =
        """{"id":"a1","ago":4000,"end":3600,"view":$view,"at":[$at],"v":[4,1314,1320,1282],"a":[1030,754,1024,250],"in":[0,17,32,900],"out":[0,0,0,5],"flow":"$flow","skip":$skip}"""

    @Test fun readsTheComputersMessage() {
        val c = Curve.read(text())!!
        assertEquals("a1", c.id)
        assertEquals(listOf(4000L, 3600f, true, 1), listOf(c.ago, c.end, c.whole, c.skip))
        assertEquals(1.314f, c.volts[1], 1e-6f)
        assertEquals(listOf(.754f, 32f, 5f), listOf(c.amps[1], c.charged[2], c.discharged[3]))
        assertEquals(listOf("charging", "discharging"), listOf(c.word(0), c.word(3)))
        assertEquals(listOf(Curve.Ink.BLUE, Curve.Ink.ORANGE), listOf(c.ink(2), c.ink(3)))
        assertFalse(Curve.read(text(view = "[0,120]"))!!.whole)
        assertEquals(listOf(0, 1, 3), listOf(-5f, 70f, 9999f).map(c::nearest))
    }

    @Test fun nonsenseIsNoCurve() {
        for (wrong in listOf("", "{}", "x", "[]", text(at = "0,60"), text(flow = "i"), text(skip = 4), text(skip = -1), text(at = "0,60,120,\"x\""))) assertNull(wrong, Curve.read(wrong))
        // from a later version
        assertEquals(4, Curve.read(text().replace("{\"id\"", "{\"new\":[1],\"id\""))!!.at.size)
    }

    @Test fun aPartOfIt() {
        val c = Curve.read(text())!!
        assertEquals(0..3, c.points(Curve.View(0f, 3600f)))
        assertEquals(0..3, c.points(Curve.View(50f, 130f)))
        // between two points: the line from one to the other goes through it
        assertEquals(2..3, c.points(Curve.View(500f, 700f)).let { it.first..it.last })
        val part = Curve.read(text(view = "[0,120]", at = "0,60,120,126"))!!
        assertTrue(part.has(Curve.View(0f, 120f)))
        assertFalse(part.has(Curve.View(0f, 500f)))
        assertTrue(c.has(Curve.View(0f, 3600f)))
    }

    @Test fun zoom() {
        val all = Curve.View(0f, 3600f)
        assertEquals(Curve.View(900f, 2700f), all.zoom(2f, 1800f, 0f, 3600f))
        // what is under the fingers stays there
        assertEquals(Curve.View(0f, 1800f), all.zoom(2f, 0f, 0f, 3600f))
        // not over the edges, not closer than half a minute, and back to all of it
        assertEquals(Curve.View(1800f, 3600f), all.zoom(2f, 1800f, 9999f, 3600f))
        assertEquals(30f, all.zoom(1e6f, 1800f, 0f, 3600f)!!.let { it.to - it.from }, .01f)
        assertNull(Curve.View(900f, 2700f).zoom(.1f, 1800f, 0f, 3600f))
        // shorter than half a minute
        assertNull(Curve.View(0f, 12f).zoom(2f, 6f, 0f, 12f))
    }

    @Test fun roundNumbers() {
        assertEquals(listOf("0:00 h", "1:05 h", "0:01:30"), listOf(0f, 3900f, 90f).map(Curve::time))
        assertEquals(listOf(0f, 900f, 1800f, 2700f, 3600f), Curve.times(Curve.View(0f, 3600f), 4))
        assertEquals(listOf(60f, 120f), Curve.times(Curve.View(30f, 170f), 4).filter { it % 60 == 0f })
        assertTrue(Curve.times(Curve.View(0f, 9e6f), 4).size <= 5)
        val (volts, digits) = Curve.values(1.28f, 1.47f)
        assertEquals(listOf("1.30", "1.35", "1.40", "1.45"), volts.map { "%.${digits}f".format(java.util.Locale.ROOT, it) })
        assertEquals(listOf(0f, 1000f, 2000f) to 0, Curve.values(0f, 2900f))
        assertEquals(listOf(1f) to 2, Curve.values(1f, 1f))
    }

    @Test fun greenIsOnlyWhatIsFull() {
        val c = Curve.read(text(flow = "-ore"))!!
        assertEquals(listOf(Curve.Ink.BLUE, Curve.Ink.ORANGE, Curve.Ink.GREEN, Curve.Ink.ORANGE), (0..3).map(c::ink))
        assertEquals(listOf("", "discharging", "ready", "empty"), (0..3).map(c::word))
    }
}
