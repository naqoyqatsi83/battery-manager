package app.batterymanager

import android.Manifest
import android.annotation.SuppressLint
import android.content.Context
import android.content.pm.PackageManager
import android.graphics.Canvas
import android.graphics.Paint
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.os.Build
import android.os.Bundle
import android.os.SystemClock
import android.util.Base64
import android.util.Log
import android.util.Size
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
import androidx.camera.core.resolutionselector.ResolutionSelector
import androidx.camera.core.resolutionselector.ResolutionStrategy
import androidx.camera.view.CameraController
import androidx.camera.view.LifecycleCameraController
import androidx.camera.view.PreviewView
import java.io.IOException
import java.net.DatagramSocket
import java.text.DateFormat
import java.util.Date
import java.util.concurrent.Executors
import zxingcpp.BarcodeReader

/** Pairs with the computer, reads the stickers of the batteries in the charger, and waits for the computer to collect that. */
@SuppressLint("SetTextI18n")
class MainActivity : ComponentActivity(), Waiting.Events {
    private lateinit var big: TextView
    private lateinit var detail: TextView
    private lateinit var pair: Button
    private lateinit var charger: Button
    private lateinit var done: Button
    private lateinit var other: Button
    private var scan = Scan()
    private lateinit var marks: Marks
    private lateinit var scanner: FrameLayout
    private lateinit var preview: PreviewView
    private lateinit var hint: TextView
    private val prefs by lazy { getSharedPreferences("computer", MODE_PRIVATE) }
    private val network by lazy { getSystemService(ConnectivityManager::class.java) }
    private val reading = Executors.newSingleThreadExecutor()
    private val reader = BarcodeReader()
    private val notes by lazy { Notes({ prefs.getString("notes", "")!! }, { prefs.edit().putString("notes", it).commit() }) }
    private var row = emptyList<Int>()
    private var forCharger = false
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
    override fun command(text: String) = notes.command(text).also { if (text != "notes") runOnUiThread(::show) }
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
        fun button(size: Float, action: () -> Unit) = Button(this).apply { isAllCaps = false; textSize = size; setPadding(2 * space, space, 2 * space, space); setOnClickListener { action() } }
        charger = button(22f) { scan(true) }.apply { text = "Scan the charger" }
        box.addView(charger, LinearLayout.LayoutParams(-2, -2).apply { topMargin = 2 * space })
        pair = button(16f) { scan(false) }
        box.addView(pair, LinearLayout.LayoutParams(-2, -2).apply { topMargin = 2 * space })

        preview = PreviewView(this)
        hint = text(18f).apply { setBackgroundColor(0xB0000000.toInt()); setTextColor(0xFFFFFFFF.toInt()) }
        scanner = FrameLayout(this).apply {
            visibility = View.GONE
            setBackgroundColor(0xFF000000.toInt())
            addView(preview)
            marks = Marks(context).also { addView(it, FrameLayout.LayoutParams(-1, -1)) }
            done = button(22f, ::keep)
            addView(LinearLayout(context).apply {
                orientation = LinearLayout.VERTICAL; gravity = Gravity.CENTER
                other = button(16f) {
                    scan.turn()
                    seen(scan.live, scan.best, scan.unsure)
                }.apply { text = "Other way round" }
                addView(done, LinearLayout.LayoutParams(-2, -2).apply { bottomMargin = space / 2 })
                addView(other, LinearLayout.LayoutParams(-2, -2).apply { bottomMargin = space })
                addView(hint, LinearLayout.LayoutParams(-1, -2))
            }, FrameLayout.LayoutParams(-1, -2, Gravity.BOTTOM))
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
        charger.visibility = if (paired) View.VISIBLE else View.GONE
        val n = notes.waiting()
        if (paired && n > 0) detail.append("\n\n${if (n == 1) "1 scan waits" else "$n scans wait"} for the computer")
        pair.text = if (paired) "Pair with another computer" else "Pair with a computer"
    }

    // ---- the camera: the computer's QR code, or the stickers ----
    private fun scan(stickersToo: Boolean) {
        forCharger = stickersToo
        if (checkSelfPermission(Manifest.permission.CAMERA) != PackageManager.PERMISSION_GRANTED) return requestPermissions(arrayOf(Manifest.permission.CAMERA), CAMERA)
        hint.text = if (forCharger) OVER else "Point the camera at the code on the computer"
        row = emptyList(); marks.show(emptyList()); done.visibility = View.GONE; other.visibility = View.GONE
        scan = Scan(); val scan = scan; val stickerScan = forCharger
        reader.options = BarcodeReader.Options(formats = setOf(if (stickerScan) BarcodeReader.Format.DATA_MATRIX else BarcodeReader.Format.QR_CODE), tryHarder = true, tryRotate = true)
        scanner.visibility = View.VISIBLE
        back.isEnabled = true
        camera = LifecycleCameraController(this).apply {
            cameraSelector = CameraSelector.DEFAULT_BACK_CAMERA
            setEnabledUseCases(CameraController.IMAGE_ANALYSIS)
            // the small squares need more than the usual 640 x 480
            imageAnalysisResolutionSelector = ResolutionSelector.Builder().setResolutionStrategy(ResolutionStrategy(Size(2560, 1440), ResolutionStrategy.FALLBACK_RULE_CLOSEST_LOWER_THEN_HIGHER)).build()
            setImageAnalysisAnalyzer(reading) { image ->
                if (stickerScan) {
                    val r = image.cropRect; val lying = image.imageInfo.rotationDegrees % 180 != 0
                    val w = (if (lying) r.height() else r.width()).toFloat()
                    val found = image.use { runCatching { reader.read(it) }.getOrDefault(emptyList()) }.mapNotNull { code ->
                        val p = code.position; val c = listOf(p.topLeft, p.topRight, p.bottomRight, p.bottomLeft)
                        Scan.number(code.text ?: "")?.let { n -> Sticker(n, c.sumOf { it.x } / 4f / w, c.sumOf { it.y } / 4f / w, (p.topRight.x - p.topLeft.x).toFloat(), (p.topRight.y - p.topLeft.y).toFloat()) }
                    }
                    scan.add(found, SystemClock.elapsedRealtime())
                    val live = scan.live; val best = scan.best; val unsure = scan.unsure
                    runOnUiThread { seen(live, best, unsure) }
                    return@setImageAnalysisAnalyzer
                }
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

    private fun seen(live: List<Sticker>, best: List<Int>, unsure: Boolean) {
        if (scanner.visibility != View.VISIBLE) return
        marks.show(live)
        if (best.size > row.size) preview.performHapticFeedback(HapticFeedbackConstants.CONFIRM)
        row = best
        done.visibility = if (row.isEmpty()) View.GONE else View.VISIBLE
        other.visibility = if (row.size > 1) View.VISIBLE else View.GONE
        done.text = if (row.size == 1) "Save this one" else "Save these ${row.size}"
        hint.text = when {
            row.size > 1 && unsure -> "Slot 1 first: ${row.joinToString()}\nThe stickers point in different directions. Is this order right?"
            row.isNotEmpty() -> "Slot 1 first: ${row.joinToString()}\nNot saved yet"
            live.isNotEmpty() -> "Hold still ..."
            else -> OVER
        }
    }

    private fun keep() {
        if (row.isEmpty()) return
        notes.add(System.currentTimeMillis() / 1000, row)
        preview.performHapticFeedback(HapticFeedbackConstants.CONFIRM)
        met = null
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
            CAMERA -> if (yes) scan(forCharger) else detail.text = "Without the camera the phone can't read the code. You can allow it in the phone's settings."
            LOCAL -> restart()
        }
    }

    /** The numbers, drawn over the camera picture. */
    private class Marks(context: Context) : View(context) {
        private var all = emptyList<Sticker>()
        private val dp = resources.displayMetrics.density
        private val back = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0xE014532D.toInt() }
        private val ink = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = -1; textSize = 20 * dp; textAlign = Paint.Align.CENTER; isFakeBoldText = true }
        fun show(s: List<Sticker>) { all = s; invalidate() }
        // the order in front, because that is what can be wrong; it isn't the slot, there may be empty ones between
        override fun onDraw(canvas: Canvas) = all.forEachIndexed { i, it ->
            val x = it.x * width; val y = it.y * width - 34 * dp; val t = if (all.size > 1) "${ORDER.getOrElse(i) { "" }}  ${it.number}" else "${it.number}"; val half = ink.measureText(t) / 2 + 9 * dp
            canvas.drawRoundRect(x - half, y - 22 * dp, x + half, y + 8 * dp, 9 * dp, 9 * dp, back)
            canvas.drawText(t, x, y, ink)
            canvas.drawCircle(it.x * width, it.y * width, 5 * dp, back)
        }
    }

    private companion object {
        const val CAMERA = 1
        const val LOCAL = 2
        const val OVER = "Hold the phone over the charger, so that all batteries are in the picture"
        val ORDER = listOf("1st", "2nd", "3rd", "4th", "5th", "6th")
    }
}
