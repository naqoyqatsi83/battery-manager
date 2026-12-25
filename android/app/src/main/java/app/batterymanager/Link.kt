package app.batterymanager

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import android.util.Base64
import android.util.Log
import java.io.IOException
import java.net.DatagramSocket
import kotlin.concurrent.thread

/**
 * The connection to the computer, one for the whole app: it is there while the app is open or its service runs. Everything
 * here happens in the main thread, except the events of Waiting.
 */
class Link private constructor(private val app: Context) : Waiting.Events {
    private val main = Handler(Looper.getMainLooper())
    private val prefs = app.getSharedPreferences("computer", Context.MODE_PRIVATE)
    private val network = app.getSystemService(ConnectivityManager::class.java)
    private val lock = app.getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "batteries:message").apply { setReferenceCounted(false) }
    private val waiting = Waiting(Build.MODEL, ::key, this)
    private val users = HashSet<Any>()
    val notes = Notes({ prefs.getString("notes", "")!! }, { prefs.edit().putString("notes", it).commit() })
    val watchers = HashSet<() -> Unit>()

    @Volatile private var wifi: Network? = null
    var computer: String? = null; private set
    var stranger = false; private set
    var vpn = false; private set
    var problem: String? = null; private set

    fun key(): ByteArray? = prefs.getString("key", null)?.let { Base64.decode(it, Base64.NO_WRAP) }

    fun pair(key: ByteArray) {
        prefs.edit().putString("key", Base64.encodeToString(key, Base64.NO_WRAP)).commit()
        computer = null; stranger = false
        restart()
    }

    /** Should the app listen while it is closed? */
    var background: Boolean
        get() = prefs.getBoolean("background", true)
        set(on) = prefs.edit().putBoolean("background", on).apply()

    fun use(who: Any) {
        if (users.isEmpty()) network.registerNetworkCallback(NetworkRequest.Builder().addTransportType(NetworkCapabilities.TRANSPORT_WIFI).build(), changes)
        if (users.add(who) && users.size == 1) restart()
    }

    fun leave(who: Any) {
        if (!users.remove(who) || users.isNotEmpty()) return
        network.unregisterNetworkCallback(changes)
        wifi = null; waiting.stop()
    }

    private val changes = object : ConnectivityManager.NetworkCallback() {
        override fun onAvailable(n: Network) { main.post { if (wifi != n) { wifi = n; restart() } } }
        override fun onLost(n: Network) { main.post { if (wifi == n) { wifi = null; restart() } } }
    }

    fun restart() {
        waiting.stop()
        problem = null
        if (users.isNotEmpty()) {
            if (wifi == null) problem = "No Wi-Fi. The phone and the computer must be in the same network."
            else try { waiting.start() } catch (_: Exception) { problem = "Something else on the phone uses the connection. Close the app and open it again." }
        }
        changed()
    }

    fun changed() { main.post { watchers.toList().forEach { it() } } }

    /** A new scan: the computer comes and gets it. */
    fun scanned(numbers: List<Int>) {
        notes.add(System.currentTimeMillis() / 1000, numbers)
        changed()
        thread { waiting.tell("new") }
    }

    // ---- from the threads of Waiting ----
    override fun tie(socket: DatagramSocket) {
        // a VPN may forbid this. Many leave the home network alone, so it is still worth waiting
        vpn = try { wifi?.bindSocket(socket); false } catch (e: IOException) { Log.i("Batteries", "not tied to the Wi-Fi: $e"); true }
    }
    override fun awake() = lock.acquire(5000)
    override fun met(computer: String) { main.post { this.computer = computer; stranger = false; changed() } }
    override fun left() { main.post { if (!waiting.connected) { computer = null; changed() } } }
    override fun stranger() { main.post { stranger = true; changed() } }
    override fun message(text: String): String? {
        val (word, rest) = text.substringBefore(' ') to text.substringAfter(' ', "")
        when (word) {
            "ping" -> return "pong"
            "ask" -> Notices.ask(app, rest.substringBefore(' '), rest.substringAfter(' ', "").split(' ').filter { it.isNotEmpty() })
            "clear" -> Notices.clear(app)
            "ready" -> Notices.ready(app, rest.substringBefore(' '), rest.substringAfter(' ', ""))
            else -> return notes.command(text).also { if (word == "got") changed() }
        }
        return null
    }

    companion object {
        @Volatile private var one: Link? = null
        fun get(c: Context) = one ?: synchronized(this) { one ?: Link(c.applicationContext).also { one = it } }
    }
}
