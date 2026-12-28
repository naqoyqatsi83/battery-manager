package app.batterymanager

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class BatteriesTest {
    private fun one(no: Int) = """{"id":"b$no","no":$no,"name":"Acme Ready","size":"AA","tech":"NiMH","rated":2600,"place":"torch","note":"Old one","retired":false,"health":"87 %","color":"green","holds":"2262 mAh"}"""
    private fun part(from: Int, next: Int?, vararg no: Int) = """{"from":$from,"next":$next,"all":[${no.joinToString(",") { one(it) }}]}"""

    @Test fun theListComesInParts() {
        var store = ""
        val b = Batteries({ store }, { store = it })
        assertEquals(0L, b.time)
        assertEquals(2, b.got("pc", part(0, 2, 1, 2), 5))
        // not before all of it is there
        assertTrue(b.all.isEmpty())
        // another computer, or a part that nobody waits for
        assertNull(b.got("other", part(2, null, 9), 5))
        assertNull(b.got("pc", part(7, null, 9), 5))
        assertNull(b.got("pc", part(2, null, 2, 3), 6))
        assertEquals(listOf(1, 2, 3), b.all.map { it.no })
        // the app was closed in the meantime
        val later = Batteries({ store }, { store = it })
        assertEquals(listOf(1, 2, 3) to 6L, later.all.map { it.no } to later.time)
        assertEquals("2262 mAh", later.all[0].holds)
        later.remove("other")
        assertEquals(3, later.all.size)
        later.remove("pc")
        assertEquals("" to 0, store to later.all.size)
    }

    @Test fun nonsenseKeepsTheOldList() {
        val b = Batteries({ "x" }, {})
        b.got("pc", part(0, null, 1), 5)
        for (wrong in listOf("", "{}", "[]", """{"from":0,"all":[{}]}""", """{"from":0,"next":4,"all":5}""")) assertNull(wrong, b.got("pc", wrong, 9))
        assertEquals(listOf(1) to 5L, b.all.map { it.no } to b.time)
        assertNull(b.got("pc", part(0, null), 9))
        assertEquals(0, b.all.size)
    }

    @Test fun finding() {
        val b = Battery(org.json.JSONObject(one(4627)))
        for (yes in listOf("", " ", "46", "4627", "acme", "TORCH old", "2600", "aa 46")) assertTrue(yes, b.hit(yes))
        for (no in listOf("27", "260", "lamp", "acme 5")) assertTrue(no, !b.hit(no))
    }

    @Test fun filters() {
        fun b(no: Int, size: String, vendor: String, place: String, inside: String = "") =
            Battery(org.json.JSONObject("""{"id":"$no","no":$no,"size":"$size","vendor":"$vendor","tech":"NiMH","place":"$place","in":"$inside"}"""))
        val all = listOf(b(1, "AAA", "Varta", "torch"), b(2, "AA", "Acme", "", "slot 1, charging"), b(3, "AA", "Varta", "clock"))
        fun shown(f: Filter) = all.filter(f::fits).map { it.no }
        val c = Choices(all, true)
        assertEquals(listOf(listOf("AA", "AAA"), listOf("Acme", "Varta"), listOf("NiMH"), listOf("clock", "torch")), listOf(c.sizes, c.vendors, c.techs, c.places))
        assertEquals(listOf(true, false), listOf(c.inside, Choices(all, false).inside))
        assertEquals(listOf(1, 2, 3), shown(Filter()))
        assertEquals(listOf(2, 3), shown(Filter().size("AA")))
        assertEquals(listOf(1, 2, 3), shown(Filter().size("AA").size("AAA")))
        assertEquals(Filter(), Filter().size("AA").size("AA"))
        assertEquals(listOf(3), shown(Filter(vendor = "Varta", place = "clock")))
        assertEquals(listOf(2), shown(Filter(inside = true)))
        assertTrue(Filter(tech = "NiMH").on && !Filter().on)
        // sold in the meantime, and the computer is gone
        assertEquals(Filter(vendor = "Acme"), Filter(setOf("AAA"), true, "Acme", place = "torch").among(Choices(listOf(all[1]), false)))
    }

    @Test fun oneBattery() {
        val text = """{"id":"b1","no":1,"name":"Acme","retired":true,"word":"good","health":"87 %","color":"green","holds":"2262 mAh","rated":2600,"life":[[500000,2300],[60,2262]],"facts":[["Type","AA"],["Note","x"]],
            "charges":[{"id":"s1","when":"today, 11:41","program":"Cycle","slot":"1","time":"3:35 h","numbers":"in 2419 mAh","held":null,"end":"still in","color":"blue"},
            {"id":"s0","when":"1 Dec","program":null,"slot":"2","time":"5 min","numbers":"","held":"900 mAh","end":"finished","color":"green"}],"more":3}"""
        val d = Details.read(text)!!
        assertEquals(listOf("Battery 1", "Acme, retired", "good: holds 2262 mAh"), listOf(d.title, d.name, d.result))
        assertEquals("Type" to "AA", d.facts[0])
        assertEquals(listOf("Cycle, slot 1, 3:35 h", "Charge, slot 2, 5 min"), d.charges.map { it.how })
        assertEquals(listOf("", "900 mAh"), d.charges.map { it.held })
        assertEquals(3, d.more)
        assertEquals(listOf(500000L to 2300, 60L to 2262) to 2600, d.life.map { it.ago to it.mah } to d.rated)
        assertEquals(0, Details.read("""{"id":"b1","no":1,"facts":[],"charges":[]}""")!!.life.size)
        // never measured, never charged
        assertEquals("", Details.read("""{"id":"b1","no":1,"name":"Acme","word":null,"facts":[],"charges":[]}""")!!.result)
        for (wrong in listOf("", "{}", """{"id":"b1","no":1}""")) assertNull(wrong, Details.read(wrong))
        assertNotNull(Version.of("3 0.6.1"))
    }
}
