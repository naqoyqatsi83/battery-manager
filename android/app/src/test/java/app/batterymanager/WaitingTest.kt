package app.batterymanager

import java.io.ByteArrayInputStream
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

    @Test fun linesHaveAnEnd() {
        fun read(s: String) = Waiting.line(ByteArrayInputStream(s.toByteArray()))
        assertEquals("BM1 desk", read("BM1 desk\nmore"))
        assertNull(read("no end"))
        assertNull(read("x".repeat(5000) + "\n"))
        assertEquals("ab", Waiting.plain("a\u0007\u00e9b"))
    }

    /** Not a test: with PHONE_AT=127.0.0.2 this is a pretend phone for a minute, for the computer's side to find. */
    @Test fun pretendPhone() {
        val at = System.getenv("PHONE_AT") ?: return
        val w = Waiting("Pretend phone", InetAddress.getByName(at), onAsked = {}, onMet = { println("met $it") })
        w.start(); Thread.sleep(20_000); w.stop()
    }
}
