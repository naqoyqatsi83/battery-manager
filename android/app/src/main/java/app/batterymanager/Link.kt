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
import android.util.Log
import java.io.IOException
import java.net.DatagramSocket
import java.util.Collections
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Executors
import kotlin.concurrent.thread

/**
 * The connections to the computers, one Link for the whole app: it is there while the app is open or its service
 * runs. Everything here happens in the main thread, except the events of Waiting.
 */
class Link private constructor(private val app: Context) : Waiting.Events {
    private val main = Handler(Looper.getMainLooper())
    private val prefs = app.getSharedPreferences("computer", Context.MODE_PRIVATE)
    private val network = app.getSystemService(ConnectivityManager::class.java)
    private val lock = app.getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "batteries:message").apply { setReferenceCounted(false) }
    val computers = Computers({ prefs.getString("computers", null) ?: before() }, { prefs.edit().putString("computers", it).remove("key").commit() })
    private val waiting = Waiting(Build.MODEL, { computers.all() }, this)
    private val users = HashSet<Any>()
    val notes = Notes({ prefs.getString("notes", "")!! }, { prefs.edit().putString("notes", it).commit() })
    private val told = Told({ prefs.getString("told", "")!! }, { prefs.edit().putString("told", it).commit() })
    private val stepped = Told({ prefs.getString("stepped", "")!! }, { prefs.edit().putString("stepped", it).commit() })
    private val filled = Told({ prefs.getString("filled", "")!! }, { prefs.edit().putString("filled", it).commit() })
    val watchers = HashSet<() -> Unit>()
    val chargers = Chargers({ prefs.getString("charger", "")!! }, { prefs.edit().putString("charger", it).apply() })
    /** Told when there is news from the charger. Not `watchers`: that is every two seconds. */
    var viewer: (() -> Unit)? = null
    /** Gets the answers to what was asked for: "list", "battery" or "curve", and what the computer says. */
    var reader: ((String, String) -> Unit)? = null
    val batteries = Batteries({ prefs.getString("batteries", "")!! }, { prefs.edit().putString("batteries", it).apply() })
    @Volatile private var looking = false
    /** One after the other: "look" and "enough" must not overtake each other. */
    private val say = Executors.newSingleThreadExecutor()
    /** The ones that are connected, with their names. */
    private val here = LinkedHashMap<String, String>()
    /** The ones that don't know what is in their charger. */
    private val asking = Collections.synchronizedSet(HashSet<String>())
    /** The ones that tell about every battery. Versions up to 0.6 only say when all are finished. */
    private val telling = Collections.synchronizedSet(HashSet<String>())

    private val mine = app.packageManager.getPackageInfo(app.packageName, 0).versionName ?: ""
    private val own = "${Version.WORDS} $mine"
    /** Connected computers: is their program older (-1) or newer (1) than this app? */
    private val fits = ConcurrentHashMap<String, Int>()
    /** So many words their programs know. */
    private val words = ConcurrentHashMap<String, Int>()

    @Volatile private var wifi: Network? = null
    fun connected(id: String) = id in here
    val computer get() = here.values.distinct().joinToString("\n").ifEmpty { null }
    /** The connected computers with a program that is older than this app. */
    val older get() = here.filterKeys { fits[it] == -1 }.values.distinct()
    /** Is a program newer than this app? */
    val old get() = here.keys.any { fits[it] == 1 }
    /** A newer release than this app, and its page. The computer looks for it, the app never asks the internet. */
    val newer get() = Version.newer(prefs.getString("newest", "")!!, mine)
    var stranger = false; private set
    var vpn = false; private set
    var problem: String? = null; private set

    /** The only pairing of the versions up to 0.6. */
    private fun before() = prefs.getString("key", null) ?: ""

    val paired get() = computers.all().isNotEmpty()

    fun pair(key: ByteArray) {
        computers.add(key)
        stranger = false
        // all of them come back at once. A computer that is paired again tries its new key only while it isn't connected
        restart()
    }

    fun remove(id: String) {
        computers.remove(id)
        chargers.remove(id)
        batteries.remove(id)
        thread { waiting.hangUp(id) }
        changed()
    }

    /** Should the app listen while it is closed? */
    var background: Boolean
        get() = prefs.getBoolean("background", true)
        set(on) = prefs.edit().putBoolean("background", on).apply()

    /** Tell about every finished battery, not only when all are finished? */
    var each: Boolean
        get() = prefs.getBoolean("each", false)
        set(on) = prefs.edit().putBoolean("each", on).apply()

    /** Also about what happens in between: charged, discharged. Then about every finished battery, too: that is the last step. */
    var steps: Boolean
        get() = prefs.getBoolean("steps", false)
        set(on) = prefs.edit().putBoolean("steps", on).apply()

    /** When a battery should be full but is still charged. On at first: that is rare, and it can be hot. */
    var full: Boolean
        get() = prefs.getBoolean("full", true)
        set(on) = prefs.edit().putBoolean("full", on).apply()

    /** Once a month, when some batteries should be measured again. Off at first. */
    var remind: Boolean
        get() = prefs.getBoolean("remind", false)
        set(on) = prefs.edit().putBoolean("remind", on).apply()

    /** A computer is there, and the phone is awake for it: is it time for the reminder? Then with a list from today. */
    private fun remind(id: String) {
        val now = System.currentTimeMillis()
        if (!remind || !background || !Reminder.time(prefs.getLong("reminded", 0), now)) return
        if (Reminder.old(batteries.time, now)) { ask("list 0", 3, id); return }
        val (title, text) = Reminder.text(batteries.all, now) ?: return
        prefs.edit().putLong("reminded", now).apply()
        Notices.due(app, title, text)
    }

    var sound: Boolean
        get() = prefs.getBoolean("sound", false)
        set(on) = prefs.edit().putBoolean("sound", on).apply()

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

    /** A new scan: a computer comes and gets it. */
    fun scanned(numbers: List<Int>) {
        notes.add(System.currentTimeMillis() / 1000, numbers)
        changed()
        thread { waiting.tell("new") }
    }

    /** Somebody looks at the app: only then the computers send what is in the charger. */
    fun look(on: Boolean) {
        looking = on
        say.execute { waiting.tell(if (on) "look" else "enough") }
        if (!on) chargers.keep()
    }

    /** Asks a computer; the answer comes to `reader`. `since`: the number of the words when this one was new. The text is what is wrong, or null. */
    private fun ask(text: String, since: Int, id: String?): String? {
        if (id == null) return Page.AWAY
        if ((words[id] ?: 0) < since) return Page.OLDER
        say.execute { waiting.tell(text, id) }
        return null
    }

    /** The one that shows its charger, or else any that is there: they have the same batteries if they share a folder. */
    private fun anybody() = charger()?.takeIf { it.connected }?.id ?: here.keys.firstOrNull()

    /** The curves, or a part of them, of a slot in the charger that is shown (`live`), or of an old charge by its id. */
    fun curve(what: String, view: Curve.View?, live: Boolean) =
        ask("curve $what" + (view?.let { " ${it.from} ${it.to}" } ?: ""), if (live) 2 else 3, if (live) charger()?.takeIf { it.connected }?.id else anybody())
    fun list() = ask("list 0", 3, anybody())
    fun battery(id: String) = ask("battery $id", 3, anybody())
    /** The answer is "placed ok", or what is wrong. */
    fun place(all: List<Battery>, place: String) = ask(UsedIn.message(all, place), 5, anybody())

    /** Main thread only. */
    fun charger() = chargers.best(here.keys, System.currentTimeMillis())

    // ---- from the threads of Waiting ----
    override fun tie(socket: DatagramSocket) {
        // a VPN may forbid this. Many leave the home network alone, so it is still worth waiting
        vpn = try { wifi?.bindSocket(socket); false } catch (e: IOException) { Log.i("Batteries", "not tied to the Wi-Fi: $e"); true }
    }
    override fun awake() = lock.acquire(5000)
    // a moment more, for what was left to the main thread. A new time replaces the one before
    override fun rest() = lock.acquire(300)
    override fun met(id: String, name: String) {
        computers.met(id, name, System.currentTimeMillis() / 1000)
        fits.remove(id); words.remove(id)
        say.execute { if (looking) waiting.tell("look", id) }
        main.post { if (waiting.connected(id)) { here[id] = name; stranger = false; changed() } }
    }
    override fun left(id: String) {
        // the question of a computer that is gone still counts, but it doesn't keep the scans from the others
        asking.remove(id)
        computers.left(id, System.currentTimeMillis() / 1000)
        main.post { if (!waiting.connected(id)) { here.remove(id); changed() } }
    }
    override fun stranger() { main.post { stranger = true; changed() } }
    override fun message(id: String, text: String): String? {
        val (word, rest) = text.substringBefore(' ') to text.substringAfter(' ', "")
        // it is the first thing a computer says. One that begins with something else doesn't know it yet
        if (word != "version" && fits.putIfAbsent(id, -1) == null) changed()
        when (word) {
            "version" -> {
                // nonsense is no reason to complain
                words[id] = Version.of(rest)?.words ?: 0
                fits[id] = Version.of(rest)?.let { theirs -> Version.of(own)?.let(theirs::compareTo) } ?: 0
                changed()
                remind(id)
                return "version $own"
            }
            "ping" -> { remind(id); return "pong" }
            "charger" -> { chargers.got(id, rest, System.currentTimeMillis()); main.post { viewer?.invoke() } }
            "curve", "battery", "placed" -> main.post { reader?.invoke(word, rest) }
            "list" -> {
                // the next part, until it is complete
                batteries.got(id, rest, System.currentTimeMillis())?.let { return "list $it" }
                remind(id)
                main.post { reader?.invoke(word, "") }
            }
            "newest" -> { prefs.edit().putString("newest", rest.take(20)).apply(); changed() }
            "ask" -> { asking.add(id); Notices.ask(app, id, rest.substringBefore(' '), rest.substringAfter(' ', "").split(' ').filter { it.isNotEmpty() }) }
            "clear" -> { asking.remove(id); if (asking.isEmpty()) Notices.clear(app) }
            "ready" -> Notices.ready(app, id, rest.substringBefore(' '), rest.substringAfter(' ', ""), show = !(each || steps) || id !in telling, sound)
            // remembered in any case: what is old when this is switched on is no news
            "done" -> { telling.add(id); told.news(rest.lines()).let { if ((each || steps) && it.isNotEmpty()) Notices.done(app, it, sound) } }
            "step" -> stepped.news(rest.lines()).let { if (steps) Notices.step(app, it) }
            "full" -> filled.news(rest.lines()).let { if (full) Notices.full(app, it) }
            // with several computers a scan is for the one that asks
            "notes" -> return if (id !in asking && asking.isNotEmpty()) "notes" else notes.command(text)
            else -> return notes.command(text).also { if (word == "got") changed() }
        }
        return null
    }

    companion object {
        @Volatile private var one: Link? = null
        fun get(c: Context) = one ?: synchronized(this) { one ?: Link(c.applicationContext).also { one = it } }
    }
}
