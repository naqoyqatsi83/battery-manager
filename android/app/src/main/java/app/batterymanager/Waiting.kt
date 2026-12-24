package app.batterymanager

import java.io.DataInputStream
import java.io.DataOutputStream
import java.io.EOFException
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.ServerSocket
import java.security.GeneralSecurityException
import java.util.Base64
import kotlin.concurrent.thread

/**
 * Waits for the computer. The computer always starts, the phone only answers: that way nobody has to open a firewall.
 *
 * 1. Search (UDP): the computer asks every address in the network, "BMQ1" + 16 random bytes; the answer is "BMA1" + the
 *    same bytes. The answer is as short as the question, so it can't be used to flood somebody else.
 * 2. Talk (TCP, same port): encrypted from the first byte (Noise.kt), with the key from the QR code. Messages have two
 *    bytes with their length in front. Whoever doesn't know the key is cut off without an answer.
 */
class Waiting(private val phone: String, private val key: () -> ByteArray?, private val events: Events, private val at: InetAddress? = null) {
    interface Events {
        /** Ties the search to the Wi-Fi, so that the answer doesn't leave through a VPN. */
        fun tie(socket: DatagramSocket) {}
        fun met(computer: String) {}
        fun stranger() {}
        /** The answer to a command of the paired computer; null ends the talk. */
        fun command(text: String): String? = null
    }

    @Volatile private var udp: DatagramSocket? = null
    @Volatile private var tcp: ServerSocket? = null

    fun start() {
        stop()
        try {
            val u = DatagramSocket(null).also { udp = it }
            u.reuseAddress = true
            events.tie(u)
            u.bind(InetSocketAddress(at, PORT))
            val t = ServerSocket().also { tcp = it }
            t.reuseAddress = true
            t.bind(InetSocketAddress(at, PORT), 4)
            thread(name = "search", isDaemon = true) { untilClosed({ u.isClosed }) { answer(u) } }
            thread(name = "talk", isDaemon = true) { untilClosed({ t.isClosed }) { talk(t) } }
        } catch (e: Exception) { stop(); throw e }
    }

    fun stop() {
        udp?.close(); tcp?.close()
        udp = null; tcp = null
    }

    private fun untilClosed(closed: () -> Boolean, step: () -> Unit) {
        while (!closed()) try { step() } catch (_: Exception) { if (!closed()) Thread.sleep(100) }
    }

    private fun answer(socket: DatagramSocket) {
        val p = DatagramPacket(ByteArray(64), 64)
        socket.receive(p)
        val a = answerTo(p.data.copyOf(p.length)) ?: return
        socket.send(DatagramPacket(a, a.size, p.socketAddress))
    }

    private fun talk(server: ServerSocket) = server.accept().use { s ->
        s.soTimeout = 5000
        val k = key() ?: return@use
        val input = DataInputStream(s.getInputStream())
        val output = DataOutputStream(s.getOutputStream())
        fun receive() = ByteArray(input.readUnsignedShort().also { if (it > LONGEST) throw GeneralSecurityException("too long") }).also(input::readFully)
        fun send(b: ByteArray) { output.write(byteArrayOf((b.size shr 8).toByte(), b.size.toByte()) + b); output.flush() }

        val noise = Noise(k, PROLOGUE)
        val computer = try { plain(String(noise.read(receive()))) } catch (_: GeneralSecurityException) { events.stranger(); return@use }
        val (answer, channel) = noise.write(phone.toByteArray())
        send(answer)
        // only this proves that it isn't a recording of an earlier hello
        if (channel.open(receive()) != "ready") return@use
        send(channel.seal("ready"))
        events.met(computer)
        while (true) send(channel.seal(events.command(try { channel.open(receive()) } catch (_: EOFException) { break }) ?: break))
    }

    companion object {
        const val PORT = 48160
        private const val LONGEST = 8192
        private val PROLOGUE = "battery-manager 1".toByteArray()

        fun answerTo(q: ByteArray): ByteArray? =
            if (q.size == 20 && String(q, 0, 4, Charsets.US_ASCII) == "BMQ1") "BMA1".toByteArray() + q.copyOfRange(4, 20) else null

        /** The key in the computer's QR code, or null if it is some other code. */
        fun invitation(code: String): ByteArray? =
            if (!code.startsWith("BMP1.")) null
            else try { Base64.getUrlDecoder().decode(code.drop(5)).takeIf { it.size == 32 } } catch (_: IllegalArgumentException) { null }

        fun plain(s: String) = s.filter { !it.isISOControl() }.take(40)
    }
}
