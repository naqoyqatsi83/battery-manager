package app.batterymanager

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ChargerTest {
    private fun text(mah: Int, ago: String = "1", fresh: Boolean = true) = """{"ago":$ago,"fresh":$fresh,"slots":[
        {"slot":"1","no":15,"name":"Acme Ready","place":null,"label":"950 mAh on the label","level":62,"color":"orange","word":"discharging","next":"empty about 19:56",
         "program":"Cycle","mah":$mah,"time":"1:08 h","volts":"1.21","amps":"0.13","fast":false,"warn":null,"danger":false},
        {"slot":"2","no":null,"name":null,"place":null,"level":5,"color":"blue","word":"charging","next":"charging","program":null,
         "mah":10,"time":"1 min","volts":null,"amps":null,"fast":false,"warn":null,"danger":false},
        {"slot":"3"}]}""".replace("\n", "")

    @Test fun readsTheComputersMessage() {
        val c = Charger.read(text(114), 100_000)!!
        assertEquals(99_000L, c.heard)
        assertEquals(listOf(false, false, true), c.slots.map { it.empty })
        val (a, b) = c.slots
        assertEquals(listOf(15, 114, 62), listOf(a.no, a.mah, a.level))
        assertEquals("1.21 V, 0.13 A, CYCLE, 1:08 h", a.numbers())
        assertEquals(listOf("950 mAh on the label", ""), listOf(a.label, b.label))
        // a program from before says neither which battery and charge it is nor how to charge it better
        assertEquals(listOf("", "", ""), listOf(a.id, a.charge, a.tip))
        val sizes = """{"ago":1,"fresh":true,"slots":[{"slot":"1","size":"C"},{"slot":"2"},{"slot":"A"}]}"""
        assertEquals(listOf("C", "AA", "9V"), Charger.read(sizes, 0)!!.slots.map { it.size })
        // nothing there is nothing, not the word "null"
        assertNull(b.no)
        assertEquals(listOf("", "", "", "1 min"), listOf(b.name, b.place, b.warn, b.numbers()))
    }

    @Test fun aResultStaysAForecastDoesNot() {
        val a = Charger.read(text(114), 0)!!.slots[0]
        assertEquals(listOf("empty about 19:56", ""), listOf(a.next(true), a.next(false)))
        val done = """{"ago":500,"fresh":false,"slots":[{"slot":"1","word":"full","next":"ready, holds 606 mAh","done":true}]}"""
        assertEquals("ready, holds 606 mAh", Charger.read(done, 0)!!.slots[0].next(false))
    }

    @Test fun nonsenseIsIgnored() {
        for (wrong in listOf("", "x", "{}", "[]", """{"slots":5}""", """{"slots":[1]}""")) assertNull(wrong, Charger.read(wrong, 0))
        // from a later version
        assertEquals(1, Charger.read("""{"new":1,"ago":0,"fresh":true,"slots":[{"slot":"1","word":"dancing","color":"pink","more":[]}]}""", 0)!!.slots.size)
    }

    @Test fun aNewerEmptyChargerWins() {
        val c = Chargers({ "" }, { })
        val now = 10_000_000L
        // one computer with two systems: the first one saw the batteries, the second one that they are out
        c.got("a", text(114, ago = "9000", fresh = false), now)
        assertEquals(listOf("Last seen in the charger, 21:08", "The computer that saw this isn't connected."), c.best(setOf("b"), now)!!.let { listOf(it.title("21:08"), it.why()) })
        val nothing = """{"ago":600,"fresh":false,"slots":[{"slot":"1"},{"slot":"2"}]}"""
        c.got("b", nothing, now)
        val b = c.best(setOf("b"), now)!!
        assertEquals(listOf("b", "The charger was empty, 23:50", "The computer doesn't hear the charger now."), listOf(b.id, b.title("23:50"), b.why()))
        c.got("b", nothing.replace("600", "0").replace("false", "true"), now)
        assertEquals(listOf("Nothing in the charger", ""), c.best(setOf("b"), now)!!.let { listOf(it.title("23:59"), it.why()) })
        c.got("b", text(5), now)
        assertEquals("In the charger", c.best(setOf("b"), now)!!.title("23:59"))
    }

    @Test fun theOneThatHearsTheCharger() {
        var store = ""
        val c = Chargers({ store }, { store = it })
        val now = 1_000_000L
        assertNull(c.best(setOf("a"), now))
        // never had a charger: nothing to show
        c.got("b", text(1, ago = "null", fresh = false), now)
        assertNull(c.best(setOf("b"), now))
        c.got("a", text(114), now)
        c.got("b", text(7, ago = "0", fresh = false), now)
        assertEquals(114, c.best(setOf("a", "b"), now)!!.charger.slots[0].mah)
        assertTrue(c.best(setOf("a", "b"), now)!!.live)
        // silent for too long, or gone: old
        assertFalse(c.best(setOf("a", "b"), now + 20_000)!!.live)
        assertFalse(c.best(emptySet(), now)!!.live)
        // the app was closed in the meantime
        c.keep()
        val later = Chargers({ store }, { store = it }).best(emptySet(), now + 86_400_000)!!
        assertEquals(now, later.charger.heard)
        assertEquals(listOf(7, false, false), listOf(later.charger.slots[0].mah, later.live, later.connected))
        c.remove("a"); c.remove("b")
        assertEquals("", store)
        store = "garbage\n\na 5 {"
        assertNull(Chargers({ store }, { store = it }).best(setOf("a"), now))
    }
}
