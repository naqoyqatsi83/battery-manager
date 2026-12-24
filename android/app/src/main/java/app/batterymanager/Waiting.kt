package app.batterymanager

import java.io.InputStream
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.ServerSocket
import kotlin.concurrent.thread

/**
 * Waits for the computer. The computer always starts, the phone only answers: that way nobody has to open a firewall.
 *
 * 1. Search (UDP): the computer asks every address in the network, "BMQ1" + 16 random bytes; the answer is "BMA1" + the
 *    same bytes. The answer is as short as the question, so it can't be used to flood somebody else.
 * 2. Talk (TCP, same port): one line each way. So far only a hello; pairing and encryption come before any real data.
 */
class Waiting(private val phone: String, private val bind: InetAddress? = null, private val onAsked: () -> Unit, private val onMet: (String) -> Unit) {
    @Volatile private var udp: DatagramSocket? = null
    @Volatile private var tcp: ServerSocket? = null

    fun start() {
        stop()
        val u = DatagramSocket(null).apply { reuseAddress = true; bind(InetSocketAddress(bind, PORT)) }
        udp = u
        val t = try { ServerSocket().apply { reuseAddress = true; bind(InetSocketAddress(bind, PORT), 4) } } catch (e: Exception) { stop(); throw e }
        tcp = t
        thread(name = "search", isDaemon = true) { untilClosed({ u.isClosed }) { answer(u) } }
        thread(name = "talk", isDaemon = true) { untilClosed({ t.isClosed }) { talk(t) } }
    }

    fun stop() {
        udp?.close(); tcp?.close()
        udp = null; tcp = null
    }

    private fun untilClosed(closed: () -> Boolean, step: () -> Unit) {
        while (!closed()) try { step() } catch (_: Exception) { if (!closed()) Thread.sleep(200) }
    }

    private fun answer(socket: DatagramSocket) {
        val p = DatagramPacket(ByteArray(64), 64)
        socket.receive(p)
        val a = answerTo(p.data.copyOf(p.length)) ?: return
        socket.send(DatagramPacket(a, a.size, p.socketAddress))
        onAsked()
    }

    private fun talk(server: ServerSocket) = server.accept().use { s ->
        s.soTimeout = 3000
        val hello = line(s.getInputStream())
        if (hello != null && hello.startsWith("BM1 ")) {
            s.getOutputStream().write("BM1 ${plain(phone)}\n".toByteArray())
            onMet(plain(hello.drop(4)))
        }
    }

    companion object {
        const val PORT = 48160
        private const val LONGEST = 100

        fun answerTo(q: ByteArray): ByteArray? =
            if (q.size == 20 && String(q, 0, 4, Charsets.US_ASCII) == "BMQ1") "BMA1".toByteArray() + q.copyOfRange(4, 20) else null

        /** One line, or null if it is too long or never ends. */
        fun line(from: InputStream): String? {
            val out = StringBuilder()
            while (out.length <= LONGEST) when (val b = from.read()) { -1 -> return null; 10 -> return out.toString(); else -> out.append(b.toChar()) }
            return null
        }

        fun plain(s: String) = s.filter { it in ' '..'~' }.take(40)
    }
}
