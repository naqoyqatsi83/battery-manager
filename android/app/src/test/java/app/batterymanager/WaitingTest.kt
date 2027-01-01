package app.batterymanager

import java.net.InetAddress
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class WaitingTest {
    @Test fun answersOnlyRealQuestions() {
        val nonce = ByteArray(16) { it.toByte() }
        assertArrayEquals("BMA1".toByteArray() + nonce, Waiting.answerTo("BMQ1".toByteArray() + nonce))
        assertNull(Waiting.answerTo("BMQ1".toByteArray()))
        assertNull(Waiting.answerTo("BMX1".toByteArray() + nonce))
    }

    @Test fun readsOnlyItsOwnCode() {
        assertArrayEquals(ByteArray(32), Waiting.invitation("BMP1." + "A".repeat(43)))
        assertNull(Waiting.invitation("4602"))
        assertNull(Waiting.invitation("BMP1.short"))
        assertNull(Waiting.invitation("BMP1." + "!".repeat(43)))
    }

    @Test fun whenAComputerWasHere() {
        var store = ""
        val c = Computers({ store }, { store = it })
        c.add(ByteArray(32) { 1 }); c.add(ByteArray(32) { 2 })
        val (a, b) = c.all().map { it.id }
        c.met(a, "One", 100)
        c.left(a, 900)
        assertEquals(listOf("One" to 900L, "" to 0L), c.all().map { it.name to it.seen })
        // removed while it was connected: it doesn't come back
        c.remove(a)
        c.left(a, 950)
        assertEquals(listOf(b), c.all().map { it.id })
    }

    @Test fun severalComputers() {
        var store = ""
        val c = Computers({ store }, { store = it })
        assertEquals(0, c.all().size)
        // as the versions up to 0.6 have kept the only one: just the key
        store = "A".repeat(43) + "="
        val old = c.all().single()
        assertArrayEquals(ByteArray(32), old.key)
        assertEquals(0L to "", old.seen to old.name)
        val new = ByteArray(32) { 7 }
        c.add(new); c.add(new)
        assertEquals(2, c.all().size)
        c.met(old.id, "Battery manager on Linux", 1000)
        assertEquals(listOf("Battery manager on Linux" to 1000L, "" to 0L), c.all().map { it.name to it.seen })
        c.remove(old.id)
        assertArrayEquals(new, c.all().single().key)
        store = "garbage\n\n" + store
        assertEquals(1, c.all().size)
    }

    @Test fun olderAndNewer() {
        fun compare(a: String, b: String) = Version.of(a)!!.compareTo(Version.of(b)!!)
        assertEquals(0, compare("1 0.6.1", "1 0.6.1-test.250"))
        assertEquals(1, compare("1 0.10.0", "1 0.9.0"))
        assertEquals(-1, compare("1 0.6.1", "2 0.6.1"))
        // the release counts more
        assertEquals(1, compare("1 1.0.0", "2 0.9.9"))
        listOf("", "1", "0.6.1", "1 0.6", "x 0.6.1", "1 0.6.x", "1 0.-6.1", "1 0.6.1 more").forEach { assertNull(it, Version.of(it)) }
    }

    @Test fun titlesOfSteps() {
        assertEquals("Battery 15 in slot 1" to "Is charged, now it is being discharged", Notices.parts("Battery 15 in slot 1 is charged, now it is being discharged"))
        assertEquals("The battery in slot A" to "Had 12 mAh left, now it is being charged", Notices.parts("The battery in slot A had 12 mAh left, now it is being charged"))
        assertEquals(listOf(15, null, null), listOf("Battery 15 in slot 1 is charged", "The battery in slot A is charged", "something else").map(Notices::number))
        assertEquals("In the charger" to "something from a later version", Notices.parts("something from a later version"))
    }

    @Test fun finishedBatteriesAreToldOnce() {
        var store = ""
        val t = Told({ store }, { store = it })
        assertEquals(listOf("a1" to "Battery 4 is ready"), t.news(listOf("a1 Battery 4 is ready")))
        assertEquals(listOf("b2" to "Battery 5 is ready"), t.news(listOf("a1 Battery 4 is ready", "b2 Battery 5 is ready")))
        assertEquals(emptyList<Pair<String, String>>(), t.news(listOf("b2 Battery 5 is ready", "", "x")))
    }

    /** Not a test: a pretend phone for tools/pretend.sh, with PHONE_AT=<address> and PHONE_CODE=<what the QR codes say, with spaces between>. */
    @Test fun pretendPhone() {
        val at = System.getenv("PHONE_AT") ?: return
        var store = ""
        val c = Computers({ store }, { store = it })
        System.getenv("PHONE_CODE").split(' ').forEach { c.add(Waiting.invitation(it)!!) }
        val w = Waiting("Pretend phone", { c.all() }, object : Waiting.Events {}, InetAddress.getByName(at))
        w.start(); Thread.sleep(25_000); w.stop()
    }

    @Test fun aNewerRelease() {
        assertEquals("0.10.0" to "https://github.com/naqoyqatsi83/battery-manager/releases/tag/v0.10.0", Version.newer("0.10.0", "0.9.0-test.12"))
        // the same, older, a test build, nothing, and what must never become an address
        listOf("0.9.0", "0.8.5", "0.10.0-test.3", "", "0.10.0/../x", "1.2", "x").forEach { assertNull(it, Version.newer(it, "0.9.0")) }
    }
}
