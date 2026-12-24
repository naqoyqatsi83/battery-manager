package app.batterymanager

import android.Manifest
import android.annotation.SuppressLint
import android.content.pm.PackageManager
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.os.Build
import android.os.Bundle
import android.util.Base64
import android.util.Log
import android.view.Gravity
import android.view.HapticFeedbackConstants
import android.view.View
import android.view.WindowInsets
import android.view.WindowManager
import android.widget.Button
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import androidx.activity.ComponentActivity
import androidx.activity.OnBackPressedCallback
import androidx.camera.core.CameraSelector
import androidx.camera.view.CameraController
import androidx.camera.view.LifecycleCameraController
import androidx.camera.view.PreviewView
import java.io.IOException
import java.net.DatagramSocket
import java.text.DateFormat
import java.util.Date
import java.util.concurrent.Executors
import zxingcpp.BarcodeReader

/** So far: pairing with the computer, and proof that they find each other. */
@SuppressLint("SetTextI18n")
class MainActivity : ComponentActivity(), Waiting.Events {
    private lateinit var big: TextView
    private lateinit var detail: TextView
    private lateinit var pair: Button
    private lateinit var scanner: FrameLayout
    private lateinit var preview: PreviewView
    private lateinit var hint: TextView
    private val prefs by lazy { getSharedPreferences("computer", MODE_PRIVATE) }
    private val network by lazy { getSystemService(ConnectivityManager::class.java) }
    private val reading = Executors.newSingleThreadExecutor()
    private val reader = BarcodeReader(BarcodeReader.Options(formats = setOf(BarcodeReader.Format.QR_CODE), tryHarder = true))
    private val waiting by lazy { Waiting(Build.MODEL, ::key, this) }
    @Volatile private var wifi: Network? = null
    private var camera: LifecycleCameraController? = null
    private var met: String? = null
    private var stranger = false
    private var vpn = false
    private var problem: String? = null

    private fun key(): ByteArray? = prefs.getString("key", null)?.let { Base64.decode(it, Base64.NO_WRAP) }

    // ---- what the waiting tells, from its own threads ----
    override fun tie(socket: DatagramSocket) {
        // a VPN may forbid this. Many leave the home network alone, so it is still worth waiting
        vpn = try { wifi?.bindSocket(socket); false } catch (e: IOException) { Log.i("Batteries", "not tied to the Wi-Fi: $e"); true }
    }
    override fun met(computer: String) = runOnUiThread { met = "$computer\n${DateFormat.getTimeInstance().format(Date())}"; stranger = false; show() }
    override fun stranger() = runOnUiThread { stranger = true; show() }

    private val wifiChanges = object : ConnectivityManager.NetworkCallback() {
        override fun onAvailable(n: Network) { wifi = n; runOnUiThread(::restart) }
        override fun onLost(n: Network) { if (wifi == n) { wifi = null; runOnUiThread(::restart) } }
    }

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        actionBar?.hide()
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        val dp = resources.displayMetrics.density
        val space = (16 * dp).toInt()
        val box = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; gravity = Gravity.CENTER }
        fun text(size: Float) = TextView(this).apply { textSize = size; gravity = Gravity.CENTER; setPadding(space, space, space, space) }
        big = text(30f).also(box::addView)
        detail = text(18f).also(box::addView)
        pair = Button(this).apply { isAllCaps = false; textSize = 18f; setPadding(2 * space, space, 2 * space, space); setOnClickListener { scan() } }
        box.addView(pair, LinearLayout.LayoutParams(-2, -2).apply { topMargin = 2 * space })

        preview = PreviewView(this)
        hint = text(18f).apply { setBackgroundColor(0xB0000000.toInt()); setTextColor(0xFFFFFFFF.toInt()) }
        scanner = FrameLayout(this).apply {
            visibility = View.GONE
            setBackgroundColor(0xFF000000.toInt())
            addView(preview)
            addView(hint, FrameLayout.LayoutParams(-1, -2, Gravity.BOTTOM))
        }
        setContentView(FrameLayout(this).apply {
            addView(box); addView(scanner)
            setOnApplyWindowInsetsListener { v, i -> i.getInsets(WindowInsets.Type.systemBars()).let { v.setPadding(it.left, it.top, it.right, it.bottom) }; i }
        })
        onBackPressedDispatcher.addCallback(this, back)
        if (Build.VERSION.SDK_INT >= 37) requestPermissions(arrayOf(Manifest.permission.ACCESS_LOCAL_NETWORK), LOCAL)
    }

    private val back = object : OnBackPressedCallback(false) { override fun handleOnBackPressed() = scanned() }

    override fun onStart() {
        super.onStart()
        network.registerNetworkCallback(NetworkRequest.Builder().addTransportType(NetworkCapabilities.TRANSPORT_WIFI).build(), wifiChanges)
        restart()
    }

    override fun onStop() { network.unregisterNetworkCallback(wifiChanges); wifi = null; waiting.stop(); scanned(); super.onStop() }
    override fun onDestroy() { reading.shutdown(); super.onDestroy() }

    private fun restart() {
        waiting.stop()
        problem = null
        if (wifi == null) problem = "No Wi-Fi. The phone and the computer must be in the same network."
        else try { waiting.start() } catch (_: Exception) { problem = "Something else on the phone uses the connection. Close the app and open it again." }
        show()
    }

    private fun show() {
        val paired = key() != null
        big.text = when {
            !paired -> "Batteries"
            problem != null -> "Not reachable"
            met != null -> "\u2713 Connected"
            else -> "Waiting for the computer"
        }
        detail.text = problem ?: when {
            !paired -> "Pair the phone with the battery manager on your computer. Its window shows a code for this."
            met != null -> met
            stranger -> "Another computer, or an old pairing, tried to connect. Pair again if it was yours."
            vpn -> "Keep this open.\n\nA VPN is on. If the computer doesn't find the phone, switch it off for a moment."
            else -> "Keep this open."
        }
        pair.text = if (paired) "Pair with another computer" else "Pair with a computer"
    }

    // ---- the QR code ----
    private fun scan() {
        if (checkSelfPermission(Manifest.permission.CAMERA) != PackageManager.PERMISSION_GRANTED) return requestPermissions(arrayOf(Manifest.permission.CAMERA), CAMERA)
        hint.text = "Point the camera at the code on the computer"
        scanner.visibility = View.VISIBLE
        back.isEnabled = true
        camera = LifecycleCameraController(this).apply {
            cameraSelector = CameraSelector.DEFAULT_BACK_CAMERA
            setEnabledUseCases(CameraController.IMAGE_ANALYSIS)
            setImageAnalysisAnalyzer(reading) { image ->
                val codes = image.use { runCatching { reader.read(it) }.getOrDefault(emptyList()) }.mapNotNull { it.text }
                val key = codes.firstNotNullOfOrNull(Waiting::invitation)
                if (key != null) runOnUiThread { paired(key) }
                else if (codes.isNotEmpty()) runOnUiThread { hint.text = "That is some other code. The right one is in the battery manager's window." }
            }
            bindToLifecycle(this@MainActivity)
        }
        preview.controller = camera
    }

    private fun paired(key: ByteArray) {
        if (scanner.visibility != View.VISIBLE) return          // a second picture of the same code
        prefs.edit().putString("key", Base64.encodeToString(key, Base64.NO_WRAP)).apply()
        preview.performHapticFeedback(HapticFeedbackConstants.CONFIRM)
        met = null; stranger = false
        scanned(); show()
    }

    private fun scanned() {
        camera?.run { clearImageAnalysisAnalyzer(); unbind() }
        camera = null
        preview.controller = null
        scanner.visibility = View.GONE
        back.isEnabled = false
    }

    override fun onRequestPermissionsResult(code: Int, permissions: Array<String>, results: IntArray) {
        super.onRequestPermissionsResult(code, permissions, results)
        val yes = results.firstOrNull() == PackageManager.PERMISSION_GRANTED
        when (code) {
            CAMERA -> if (yes) scan() else detail.text = "Without the camera the phone can't read the code. You can allow it in the phone's settings."
            LOCAL -> restart()
        }
    }

    private companion object { const val CAMERA = 1; const val LOCAL = 2 }
}
