package app.batterymanager

import org.json.JSONObject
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

    private fun some(no: Int, vendor: String, size: String, held: Int?, retired: Boolean = false, tech: String = "NiMH"): Battery {
        val health = when {
            tech == "Li-ion" -> """"health":"not for this charger","color":"red","""
            held == null -> ""
            else -> """"health":"${held / 10} %","holds":"$held mAh","color":"${if (held >= 800) "green" else if (held >= 600) "orange" else "red"}","""
        }
        return Battery(org.json.JSONObject("""{$health"id":"b$no","no":$no,"name":"$vendor X","vendor":"$vendor","size":"$size","tech":"$tech","rated":1000,"retired":$retired}"""))
    }

    /** The same batteries as in the test of the window (fleet.rs), and the same numbers. */
    private val fleet = listOf(
        some(1, "Acme", "AAA", 500), some(2, "Acme", "AAA", 900), some(3, "Acme", "AAA", 700), some(4, "Volt", "AA", 800),
        some(5, "Volt", "AA", 100, retired = true), some(6, "Volt Li", "AA", null, tech = "Li-ion"), some(7, "Zed", "AA", null),
    )

    @Test fun allTogether() {
        val f = Fleet(fleet)
        assertEquals(listOf(6, 1, 4, 5), listOf(f.count, f.retired, f.measured, f.possible))
        // exactly 80 % is good, and the Li-ion battery is in no part
        assertEquals(listOf(2, 1, 1, 1), Health.entries.map { f.health[it] })
        assertEquals(listOf("AA" to 3, "AAA" to 3), f.sizes.map { it.name to it.count })
        assertEquals(listOf("Acme" to 3, "Volt" to 1, "Volt Li" to 1, "Zed" to 1), f.vendors.map { it.name to it.count })
        assertEquals(listOf("Volt X" to 80.0, "Acme X" to 70.0, "Volt Li X" to null, "Zed X" to null), f.kinds.map { it.name to it.middle })
        assertEquals(listOf(true, true, false, true), f.kinds.map { it.possible })
        assertEquals(listOf("AA" to listOf(4, 6, 7), "AAA" to listOf(2, 3, 1)), f.wall.map { (s, all) -> s to all.map { it.no } })
        assertEquals("66 % and -", "${Fleet.share(2, 3)} and ${Fleet.share(0, 0)}")
        val none = Fleet(emptyList())
        assertEquals(listOf(0, 0, 0, 0), listOf(none.count, none.measured, none.vendors.size, none.kinds.size))
    }

    @Test fun manyVendors() {
        val all = (1..7).flatMap { v -> (1..v).map { some(v * 10 + it, "V$v", "AA", null) } }
        val f = Fleet(all)
        assertEquals(listOf("V7" to 0, "V6" to 1, "V5" to 2, "V4" to 3, "others" to null), f.vendors.map { it.name to it.place })
        assertEquals(6 to listOf("V3 3", "V2 2", "V1 1"), f.vendors.last().count to f.others)
        // a tap on the others shows just these, as long as there are any
        val small = Filter(others = f.small, active = true)
        assertEquals(listOf(11, 21, 22, 31, 32, 33), all.filter(small.among(Choices(all, true))::fits).map { it.no })
        assertEquals(Filter(), small.among(Choices(listOf(all.last()), true)))
        // 7, 6, 5, 4 and 6 of 28, from the top
        assertEquals(listOf("V7", "V6", "others", "others"), listOf(0f, .26f, .8f, .99f).map { Fleet.under(f.vendors, it)?.name })
        assertNull(Fleet.under(emptyList(), .5f))
    }

    private fun cell(no: Int, held: Int?, kind: String = "one", tech: String = "NiMH", place: String = "", retired: Boolean = false, size: String = "AA") = Battery(org.json.JSONObject(
        """{"id":"b${no + 10}","no":$no,"name":"$kind","size":"$size","tech":"$tech","rated":2000,"place":"$place","retired":$retired""" +
            (if (tech == "Li-ion") ""","health":"not for this charger","color":"red"}""" else if (held == null) "}" else ""","health":"90 %","color":"green","holds":"$held mAh"}""")))
    private fun numbers(f: List<Fit>) = f.map { x -> x.all.map { it.no } }

    @Test fun measureAgain() {
        val day = DateUnits.DAY; val now = 1000 * day
        fun b(no: Int, left: Int?, more: String = "", health: String = "90 %") = """{"id":"b$no","no":$no,"name":"x","size":"AA","tech":"NiMH","rated":2000,"health":"$health","color":"green"${if (left == null) "" else ""","left":$left"""}$more}"""
        fun list(vararg all: String, time: Long = now): Batteries {
            val x = Batteries({ "" }, {})
            assertNull(x.got("pc", """{"from":0,"next":null,"all":[${all.joinToString(",")}]}""", time))
            return x
        }
        // it counts on while no computer is there, also after the app was closed
        var store = ""
        val x = Batteries({ store }, { store = it })
        x.got("pc", """{"from":0,"next":null,"all":[${b(1, 2)},${b(2, null)},${b(3, 1, ""","retired":true""")}]}""", now)
        for (y in listOf(x, Batteries({ store }, { store = it }))) {
            val (one, two, three) = y.all
            assertEquals(listOf(2, 2, 1, 0, -5), listOf(now, now + day - 1, now + day, now + 2 * day, now + 7 * day).map { one.left(it) })
            assertTrue(!one.due(now + day) && one.due(now + 2 * day))
            // an older program doesn't say it, and a retired one doesn't matter
            assertTrue(two.left(now) == null && !two.due(now) && three.left(now) == null)
        }
        // the reminder
        assertNull(Reminder.text(list(b(1, 5), b(2, null)).all, now))
        assertEquals("A battery should be measured again" to "1. A new CYCLE tells how good it is.", Reminder.text(list(b(1, 0), b(2, 15)).all, now))
        // the others of the same week, or nobody would hear about them for a month
        assertEquals("A battery should be measured again" to "1 now, and 2 more in the next two weeks. A new CYCLE tells how good they are.", Reminder.text(list(b(1, 0), b(2, 1), b(3, 14), b(4, 15), b(5, null)).all, now))
        val many = list(*(1..12).map { b(it, -it) }.toTypedArray()).all
        assertEquals("12 batteries should be measured again" to "12, 11, 10, 9, 8, 7, 6, 5, 4, 3 and 2 more. A new CYCLE tells how good they are.", Reminder.text(many, now))
        assertTrue(Reminder.time(0, now) && Reminder.time(now - 30 * day, now) && !Reminder.time(now - 29 * day, now) && Reminder.time(now + day, now))
        assertTrue(Reminder.old(0, now) && !Reminder.old(now - 1000, now) && Reminder.old(now - day, now))
        // the number on the page Fleet, and what it opens. These are asked for today
        val today = list(b(1, -3), b(2, 100), b(3, null, health = ""), time = System.currentTimeMillis()).all
        assertEquals(1, Fleet(today).again)
        assertEquals(listOf(1, 3), today.filter { Filter(active = true, measure = true).fits(it) }.map { it.no })
        val week = list(b(1, -3), b(2, 100), b(3, 7), time = System.currentTimeMillis()).all
        assertEquals(listOf(1) to listOf(1, 3), Filter(measure = true).let { f -> week.filter(f::fits).map { it.no } to week.filter(f.copy(soon = true)::fits).map { it.no } })
        assertEquals(Filter(), Filter(measure = true, soon = true).among(Choices(listOf(today[1]), true)))
    }

    /** The same as in the window (sets.rs). */
    @Test fun aSetThatFits() {
        // what they hold counts, not the percent
        val three = listOf(cell(1, 1200, "small"), cell(2, 1830, "middle"), cell(3, 1800, "big"))
        val two = Sets.find(three, "AA", 2, false)
        assertEquals(listOf(listOf(2, 3)), numbers(two))
        assertTrue(!two[0].sameKind && two[0].apart < .02)
        // three only with the small one: it is said how bad that is
        assertTrue(Sets.find(three, "AA", 3, false).single().apart > .3)
        assertTrue(Sets.find(three, "AA", 4, false).isEmpty() && Sets.find(three, "AA", 1, false).isEmpty())

        // the same type first, then the strongest; 7 lies between 1 and 2, and 5 and 6 don't fit
        val held = listOf(1900, 1880, 1500, 1490, 1000, 700)
        val seven = held.mapIndexed { i, x -> cell(i + 1, x) } + cell(7, 1885, "other", "NiMH, ready to use")
        assertEquals(listOf(listOf(1, 2), listOf(3, 4)), numbers(Sets.find(seven, "AA", 2, false)))
        assertEquals(listOf(listOf(1, 7, 2)), numbers(Sets.find(seven, "AA", 3, false)))
    }

    @Test fun whoIsLeftOut() {
        val all = listOf(
            cell(1, 1800), cell(2, 1800, retired = true), cell(3, 1800, place = "torch"), cell(4, 1800, "zinc", "NiZn"),
            cell(5, null, "lithium", "Li-ion"), cell(6, 1800, size = "AAA"), cell(7, null),
        )
        // 1 and 4 hold the same, but don't have the same voltage
        assertTrue(Sets.find(all, "AA", 2, false).isEmpty())
        assertEquals(listOf(listOf(1, 3)), numbers(Sets.find(all, "AA", 2, true)))
        assertEquals(Sets.Left(2, 1, 1), Sets.left(all, "AA"))
        assertEquals(listOf("AA", "AA"), listOf(Sets.usual(all), Sets.usual(emptyList())))
    }

    @Test fun neverAnotherNumberThanTheComputer() {
        fun part(health: Int, holds: String) = Battery(org.json.JSONObject("""{"id":"a","no":1,"rated":950,"health":"$health %","color":"orange","holds":"$holds"}""")).part!!
        // 759.6 mAh are 79 %, but rounded to 760 they would be 80
        assertEquals("79 %", Fleet.percent(part(79, "760 mAh")))
        for (p in 0..110) assertEquals("$p %", Fleet.percent(part(p, "")))
    }

    @Test fun fromTheFleetToTheList() {
        fun shown(f: Filter) = fleet.filter(f.among(Choices(fleet, true))::fits).map { it.no }
        assertEquals(listOf(1, 2, 3, 4, 6, 7), shown(Filter(active = true)))
        assertEquals(listOf(listOf(2, 4), listOf(3), listOf(1), listOf(7)), Health.entries.map { shown(Filter(health = it)) })
        assertEquals(listOf(4), shown(Filter(kind = "Volt X, AA, 1000 mAh", active = true)))
        assertEquals(listOf(4, 5), shown(Filter(kind = "Volt X, AA, 1000 mAh")))
        // nothing there to choose it from
        assertEquals(Filter(), Filter(health = Health.WEAK, kind = "gone", active = true).among(Choices(listOf(fleet[1]), true)))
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

    @Test fun usedIn() {
        fun b(no: Int, place: String) = Battery(JSONObject("""{"id":"id$no","no":$no,"name":"Acme","size":"C","tech":"NiMH","rated":3000}""").put("place", place))
        val all = listOf(b(3, "torch"), b(1, ""), b(2, "radio"), b(4, "torch"))
        assertEquals("place id3,id1 Christmas lights", UsedIn.message(all.take(2), "  Christmas \n lights "))
        assertEquals("place id1", UsedIn.message(listOf(all[1]), " "))
        assertEquals(listOf("torch", "radio"), UsedIn.known(all))
        assertEquals(listOf("Battery 2 is used in", "1, 3 are used in"), listOf(all.subList(2, 3), all.take(2)).map(UsedIn::title))
    }
}
