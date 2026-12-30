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
 *    bytes with their length in front. Every paired computer has its own key and its own connection.
 *    Whoever knows none of the keys is cut off without an answer. The connection then stays open, so that both can speak
 *    at any time; while nothing happens, there is one sign of life every five minutes.
 */
class Waiting(private val phone: String, private val keys: () -> List<Computers.One>, private val events: Events, private val at: InetAddress? = null) {
    interface Events {
        /** Ties the search to the Wi-Fi, so that the answer doesn't leave through a VPN. */
        fun tie(socket: DatagramSocket) {}
        /** Something has arrived: keeps the phone awake until it is dealt with. */
        fun awake() {}
        /** The message is dealt with: the phone may sleep again. */
        fun rest() {}
        fun met(id: String, name: String) {}
        fun left(id: String) {}
        fun stranger() {}
        /** The answer to a message of a paired computer; null: none. */
        fun message(id: String, text: String): String? = null
    }

    private class Talk(val socket: Socket, private val channel: Noise.Channel) {
        private val output = socket.getOutputStream()
        // sealing and sending in one: the messages must leave in the order of their numbers
        @Synchronized fun send(text: String) = write(output, channel.seal(text))
    }

    @Volatile private var udp: DatagramSocket? = null
    @Volatile private var tcp: ServerSocket? = null
    private val talks = HashMap<String, Talk>()
    private val strangers = Semaphore(4)

    fun connected(id: String) = synchronized(talks) { id in talks }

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
        udp?.close(); tcp?.close()
        everybody().forEach { it.socket.close() }
        udp = null; tcp = null
    }

    private fun everybody() = synchronized(talks) { talks.values.toList() }

    fun hangUp(id: String) { synchronized(talks) { talks[id] }?.socket?.close() }

    /** Tells all computers that are there, or only this one, something without being asked. Not from the main thread. */
    fun tell(text: String, id: String? = null) =
        (if (id == null) everybody() else listOfNotNull(synchronized(talks) { talks[id] })).forEach { try { it.send(text) } catch (_: IOException) {} }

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
            var mine: Pair<String, Talk>? = null
            try {
                s.use {
                    val (id, name, channel) = try { greet(s) } finally { strangers.release() } ?: return@use
                    val t = Talk(s, channel)
                    mine = id to t
                    // the newest one counts: after a restart of the computer the old one is a ghost
                    synchronized(talks) { talks.put(id, t) }?.socket?.close()
                    // removed while it was connecting
                    if (keys().none { it.id == id }) return@use
                    events.met(id, name)
                    s.soTimeout = QUIET
                    val input = DataInputStream(s.getInputStream())
                    while (true) {
                        val text = channel.open(read(input))
                        events.awake()
                        try { events.message(id, text)?.let(t::send) } finally { events.rest() }
                    }
                }
            } catch (_: IOException) {
            } catch (_: GeneralSecurityException) {
            } finally {
                mine?.let { (id, t) -> if (synchronized(talks) { talks.remove(id, t) }) events.left(id) }
            }
        }
    }

    /** The id of the computer's key, its name and the encrypted channel, or null if it isn't a paired one. */
    private fun greet(s: Socket): Triple<String, String, Noise.Channel>? {
        s.soTimeout = 5000
        val all = keys().ifEmpty { return null }
        val input = DataInputStream(s.getInputStream())
        events.awake()
        val hello = read(input)
        // it doesn't say which key it has: the right one is the one that fits
        val (id, noise, name) = all.firstNotNullOfOrNull {
            val noise = Noise(it.key, PROLOGUE)
            try { Triple(it.id, noise, plain(String(noise.read(hello)))) } catch (_: GeneralSecurityException) { null }
        } ?: run { events.stranger(); return null }
        val (answer, channel) = noise.write(phone.toByteArray())
        write(s.getOutputStream(), answer)
        // only this proves that it isn't a recording of an earlier hello
        if (channel.open(read(input)) != "ready") return null
        write(s.getOutputStream(), channel.seal("ready"))
        return Triple(id, name, channel)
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
