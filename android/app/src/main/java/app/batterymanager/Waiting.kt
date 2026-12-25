package app.batterymanager

import java.io.DataInputStream
import java.io.IOException
import java.io.OutputStream
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.ServerSocket
import java.net.Socket
import java.security.GeneralSecurityException
import java.util.Base64
import java.util.concurrent.Semaphore
import kotlin.concurrent.thread

/**
 * Waits for the computer. The computer always starts, the phone only answers: that way nobody has to open a firewall.
 *
 * 1. Search (UDP): the computer asks every address in the network, "BMQ1" + 16 random bytes; the answer is "BMA1" + the
 *    same bytes. The answer is as short as the question, so it can't be used to flood somebody else.
 * 2. Talk (TCP, same port): encrypted from the first byte (Noise.kt), with the key from the QR code. Messages have two
 *    bytes with their length in front. Whoever doesn't know the key is cut off without an answer. The connection then stays
 *    open, so that both can speak at any time; while nothing happens, there is one sign of life every five minutes.
 */
class Waiting(private val phone: String, private val key: () -> ByteArray?, private val events: Events, private val at: InetAddress? = null) {
    interface Events {
        /** Ties the search to the Wi-Fi, so that the answer doesn't leave through a VPN. */
        fun tie(socket: DatagramSocket) {}
        /** Something has arrived: keeps the phone awake until it is dealt with. */
        fun awake() {}
        fun met(computer: String) {}
        fun left() {}
        fun stranger() {}
        /** The answer to a message of the paired computer; null: none. */
        fun message(text: String): String? = null
    }

    private class Talk(val socket: Socket, private val channel: Noise.Channel) {
        private val output = socket.getOutputStream()
        // sealing and sending in one: the messages must leave in the order of their numbers
        @Synchronized fun send(text: String) = write(output, channel.seal(text))
    }

    @Volatile private var udp: DatagramSocket? = null
    @Volatile private var tcp: ServerSocket? = null
    @Volatile private var talk: Talk? = null
    private val strangers = Semaphore(4)

    val connected get() = talk != null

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
            thread(name = "door", isDaemon = true) { untilClosed({ t.isClosed }) { open(t.accept()) } }
        } catch (e: Exception) { stop(); throw e }
    }

    fun stop() {
        udp?.close(); tcp?.close(); talk?.socket?.close()
        udp = null; tcp = null
    }

    /** Tells the computer something without being asked. Not from the main thread. False: it isn't there. */
    fun tell(text: String): Boolean = try { talk?.send(text) != null } catch (_: IOException) { false }

    private fun untilClosed(closed: () -> Boolean, step: () -> Unit) {
        while (!closed()) try { step() } catch (_: Exception) { if (!closed()) Thread.sleep(100) }
    }

    private fun answer(socket: DatagramSocket) {
        val p = DatagramPacket(ByteArray(64), 64)
        socket.receive(p)
        val a = answerTo(p.data.copyOf(p.length)) ?: return
        events.awake()
        socket.send(DatagramPacket(a, a.size, p.socketAddress))
    }

    private fun open(s: Socket) {
        // nobody who doesn't know the key can keep more than a few threads busy, and those only for five seconds
        if (!strangers.tryAcquire()) return s.close()
        thread(name = "talk", isDaemon = true) {
            var mine: Talk? = null
            try {
                s.use {
                    val channel = try { greet(s) } finally { strangers.release() } ?: return@use
                    val t = Talk(s, channel.second)
                    mine = t
                    // the newest one counts: after a restart of the computer the old one is a ghost
                    val before = synchronized(this) { talk.also { talk = t } }
                    before?.socket?.close()
                    events.met(channel.first)
                    s.soTimeout = QUIET
                    val input = DataInputStream(s.getInputStream())
                    while (true) {
                        val text = channel.second.open(read(input))
                        events.awake()
                        events.message(text)?.let(t::send)
                    }
                }
            } catch (_: IOException) {
            } catch (_: GeneralSecurityException) {
            } finally {
                val last = synchronized(this) { (mine != null && talk === mine).also { if (it) talk = null } }
                if (last) events.left()
            }
        }
    }

    /** The computer's name and the encrypted channel, or null if it isn't the paired one. */
    private fun greet(s: Socket): Pair<String, Noise.Channel>? {
        s.soTimeout = 5000
        val noise = Noise(key() ?: return null, PROLOGUE)
        val input = DataInputStream(s.getInputStream())
        events.awake()
        val computer = try { plain(String(noise.read(read(input)))) } catch (_: GeneralSecurityException) { events.stranger(); return null }
        val (answer, channel) = noise.write(phone.toByteArray())
        write(s.getOutputStream(), answer)
        // only this proves that it isn't a recording of an earlier hello
        if (channel.open(read(input)) != "ready") return null
        write(s.getOutputStream(), channel.seal("ready"))
        return computer to channel
    }

    companion object {
        const val PORT = 48160
        private const val LONGEST = 8192
        /** Longer than two signs of life: then the computer is gone. */
        private const val QUIET = 11 * 60_000
        private val PROLOGUE = "battery-manager 1".toByteArray()

        private fun read(input: DataInputStream) =
            ByteArray(input.readUnsignedShort().also { if (it > LONGEST) throw GeneralSecurityException("too long") }).also(input::readFully)
        private fun write(output: OutputStream, b: ByteArray) { output.write(byteArrayOf((b.size shr 8).toByte(), b.size.toByte()) + b); output.flush() }

        fun answerTo(q: ByteArray): ByteArray? =
            if (q.size == 20 && String(q, 0, 4, Charsets.US_ASCII) == "BMQ1") "BMA1".toByteArray() + q.copyOfRange(4, 20) else null

        /** The key in the computer's QR code, or null if it is some other code. */
        fun invitation(code: String): ByteArray? =
            if (!code.startsWith("BMP1.")) null
            else try { Base64.getUrlDecoder().decode(code.drop(5)).takeIf { it.size == 32 } } catch (_: IllegalArgumentException) { null }

        fun plain(s: String) = s.filter { !it.isISOControl() }.take(40)
    }
}
