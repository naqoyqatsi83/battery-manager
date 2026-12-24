package app.batterymanager

import java.net.InetAddress
import org.junit.Assert.assertArrayEquals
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

    /** Not a test: a pretend phone for tools/pretend.sh, with PHONE_AT=<address> and PHONE_CODE=<what the QR code says>. */
    @Test fun pretendPhone() {
        val at = System.getenv("PHONE_AT") ?: return
        val key = Waiting.invitation(System.getenv("PHONE_CODE"))
        val w = Waiting("Pretend phone", { key }, object : Waiting.Events {}, InetAddress.getByName(at))
        w.start(); Thread.sleep(12_000); w.stop()
    }
}
