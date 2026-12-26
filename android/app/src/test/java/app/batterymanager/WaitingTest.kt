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

    @Test fun finishedBatteriesAreToldOnce() {
        var store = ""
        val t = Told({ store }, { store = it })
        assertEquals(listOf("Battery 4 is ready"), t.news(listOf("a1 Battery 4 is ready")))
        assertEquals(listOf("Battery 5 is ready"), t.news(listOf("a1 Battery 4 is ready", "b2 Battery 5 is ready")))
        assertEquals(emptyList<String>(), t.news(listOf("b2 Battery 5 is ready", "", "x")))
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
}
