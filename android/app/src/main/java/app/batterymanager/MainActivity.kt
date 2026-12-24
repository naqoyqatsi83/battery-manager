package app.batterymanager

import android.Manifest
import android.app.Activity
import android.os.Build
import android.os.Bundle
import android.view.Gravity
import android.view.WindowInsets
import android.view.WindowManager
import android.widget.LinearLayout
import android.widget.TextView
import java.net.Inet4Address
import java.net.NetworkInterface
import java.text.DateFormat
import java.util.Date

/** Trial version: only shows whether the computer finds the phone. */
class MainActivity : Activity() {
    private lateinit var big: TextView
    private lateinit var detail: TextView
    private lateinit var address: TextView
    private var asked = 0
    private val waiting by lazy {
        Waiting(Build.MODEL, onAsked = { runOnUiThread { asked++; show() } }, onMet = { runOnUiThread { met = "$it\n${DateFormat.getTimeInstance().format(Date())}"; show() } })
    }
    private var met: String? = null
    private var problem: String? = null

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        actionBar?.hide()
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        val dp = resources.displayMetrics.density
        val box = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; gravity = Gravity.CENTER }
        fun text(size: Float) = TextView(this).apply { textSize = size; gravity = Gravity.CENTER; val p = (16 * dp).toInt(); setPadding(p, p, p, p); box.addView(this) }
        big = text(32f); detail = text(18f); address = text(16f)
        box.setOnApplyWindowInsetsListener { v, i ->
            if (Build.VERSION.SDK_INT >= 30) i.getInsets(WindowInsets.Type.systemBars()).let { v.setPadding(it.left, it.top, it.right, it.bottom) }
            i
        }
        setContentView(box)
        if (Build.VERSION.SDK_INT >= 37) requestPermissions(arrayOf(Manifest.permission.ACCESS_LOCAL_NETWORK), 1)
    }

    override fun onStart() {
        super.onStart()
        problem = try { waiting.start(); null } catch (e: Exception) { e.message ?: "The port is busy" }
        show()
    }

    override fun onStop() { waiting.stop(); super.onStop() }

    private fun show() {
        big.text = when { problem != null -> "That didn't work"; met != null -> "\u2713 Connected"; asked > 0 -> "The computer is asking ..."; else -> "Waiting for the computer" }
        detail.text = problem ?: met ?: "Keep this open and start the search on the computer."
        address.text = "This phone: ${addresses().ifEmpty { listOf("no Wi-Fi") }.joinToString()}"
    }

    private fun addresses() = NetworkInterface.getNetworkInterfaces().toList()
        .filter { it.isUp && it.name.startsWith("wlan") }
        .flatMap { it.inetAddresses.toList() }.filterIsInstance<Inet4Address>().mapNotNull { it.hostAddress }
}
