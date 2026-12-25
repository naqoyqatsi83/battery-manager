package app.batterymanager

import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.util.Log

/** Keeps the connection while the app is closed. */
class Listener : Service() {
    private val link by lazy { Link.get(this) }
    private val show = { Notices.update(this, Notices.listening(this, text())) }
    private fun text() = if (link.computer != null) "Connected with the computer" else "Waiting for the computer"

    override fun onBind(intent: Intent?) = null

    override fun onCreate() {
        super.onCreate()
        startForeground(Notices.LISTENING, Notices.listening(this, text()), ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE)
        link.watchers.add(show)
        link.use(this)
    }

    override fun onStartCommand(intent: Intent?, flags: Int, id: Int) = START_STICKY
    override fun onDestroy() { link.watchers.remove(show); link.leave(this); super.onDestroy() }

    /** After a restart of the phone, or an update of the app. */
    class Boot : BroadcastReceiver() {
        override fun onReceive(c: Context, i: Intent) {
            if (i.action in setOf(Intent.ACTION_BOOT_COMPLETED, Intent.ACTION_MY_PACKAGE_REPLACED)) follow(c)
        }
    }

    companion object {
        /** Runs if it should, stops if it shouldn't. */
        fun follow(c: Context) {
            val link = Link.get(c)
            val i = Intent(c, Listener::class.java)
            try { if (link.background && link.key() != null) c.startForegroundService(i) else c.stopService(i) }
            catch (e: IllegalStateException) { Log.w("Batteries", "not allowed to listen in the background: $e") }
        }
    }
}
