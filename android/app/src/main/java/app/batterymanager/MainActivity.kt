package app.batterymanager

import android.Manifest
import android.annotation.SuppressLint
import android.app.AlertDialog
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.graphics.Canvas
import android.graphics.Paint
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.SystemClock
import android.util.Size
import android.view.Gravity
import android.view.HapticFeedbackConstants
import android.view.View
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.widget.Button
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.OnBackPressedCallback
import androidx.camera.core.CameraSelector
import androidx.camera.core.resolutionselector.ResolutionSelector
import androidx.camera.core.resolutionselector.ResolutionStrategy
import androidx.camera.view.CameraController
import androidx.camera.view.LifecycleCameraController
import androidx.camera.view.PreviewView
import java.util.concurrent.Executors
import zxingcpp.BarcodeReader

/** Pairs with the computers, and reads the stickers of the batteries in the charger. The connection itself is in Link. */
@SuppressLint("SetTextI18n")
class MainActivity : ComponentActivity() {
    private lateinit var big: TextView
    private lateinit var detail: TextView
    private lateinit var version: TextView
    private var plain = 0
    private lateinit var inside: ChargerView
    private lateinit var curves: CurvePage
    private lateinit var list: BatteriesPage
    private lateinit var one: BatteryPage
    private lateinit var fleet: FleetPage
    private lateinit var sets: SetPage
    private lateinit var settings: SettingsPage
    private lateinit var drawer: Button
    private lateinit var together: Button
    private lateinit var choices: Button
    private lateinit var pair: Button
    private lateinit var charger: Button
    private lateinit var done: Button
    private lateinit var other: Button
    private var scan = Scan()
    private lateinit var marks: Marks
    private lateinit var scanner: FrameLayout
    private lateinit var preview: PreviewView
    private lateinit var hint: TextView
    private lateinit var light: Button
    private var lit = false
    private val link by lazy { Link.get(this) }
    private val watch: () -> Unit = { show() }
    /** Also without news: they get old. */
    private val clock = object : Runnable { override fun run() { showCharger(); inside.postDelayed(this, 5000) } }
    private val reading = Executors.newSingleThreadExecutor()
    private val reader = BarcodeReader()
    private var row = emptyList<Int>()
    private var forCharger = false
    /** To look for a battery, not for the charger. */
    private var finding = false
    private var camera: LifecycleCameraController? = null
    /** The camera was allowed or not; until then the wish to scan waits. */
    private var refused = false

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        actionBar?.hide()
        val dp = resources.displayMetrics.density
        val space = (16 * dp).toInt()
        val box = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; gravity = Gravity.CENTER; setPadding(space, 0, space, 0) }
        fun text(size: Float) = TextView(this).apply { textSize = size; gravity = Gravity.CENTER; setPadding(space, space, space, space) }
        big = text(30f).also(box::addView)
        detail = text(18f).also(box::addView)
        inside = ChargerView(this) { curves.open(it); opened() }.also { box.addView(it, LinearLayout.LayoutParams(-1, -2)) }
        charger = Push(this, "Scan the charger", Push.Kind.MAIN, 20f) { scan(true) }
        pair = Push(this, "Pair with a computer", Push.Kind.MAIN, 20f) { scan(false) }
        drawer = Push(this, "Batteries") { list.open(); opened() }
        together = Push(this, "Fleet") { fleet.open(); opened() }
        choices = Push(this, "Settings") { settings.open(); opened() }
        box.addView(Push.row(this, drawer, together, choices), LinearLayout.LayoutParams(-1, -2).apply { topMargin = space; bottomMargin = space / 2 })
        box.addView(pair, LinearLayout.LayoutParams(-2, -2).apply { bottomMargin = space })

        preview = PreviewView(this)
        hint = text(18f).apply { setBackgroundColor(0xB0000000.toInt()); setTextColor(0xFFFFFFFF.toInt()) }
        scanner = FrameLayout(this).apply {
            visibility = View.GONE
            // only while it is seen: the other pages may be left open, and the screen goes off as always
            keepScreenOn = true
            setBackgroundColor(0xFF000000.toInt())
            addView(preview)
            marks = Marks(context).also { addView(it, FrameLayout.LayoutParams(-1, -1)) }
            done = Push(context, "", Push.Kind.MAIN, 20f, ::keep)
            addView(LinearLayout(context).apply {
                orientation = LinearLayout.VERTICAL; gravity = Gravity.CENTER
                other = Push(context, "Other way round", Push.Kind.OVER) {
                    scan.turn()
                    seen(scan.live, scan.best, scan.unsure)
                }
                addView(done, LinearLayout.LayoutParams(-2, -2).apply { bottomMargin = space / 2 })
                addView(other, LinearLayout.LayoutParams(-2, -2).apply { bottomMargin = space })
                addView(hint, LinearLayout.LayoutParams(-1, -2))
            }, FrameLayout.LayoutParams(-1, -2, Gravity.BOTTOM))
            light = Push(context, "Light on", Push.Kind.OVER) { shine(!lit) }
            if (!packageManager.hasSystemFeature(PackageManager.FEATURE_CAMERA_FLASH)) light.visibility = View.GONE
            addView(light, FrameLayout.LayoutParams(-2, -2, Gravity.TOP or Gravity.END).apply { setMargins(space, space, space, space) })
        }
        plain = big.currentTextColor
        version = text(14f).apply { setPadding(space, space / 2, space, space / 2) }
        // the button and the version stay where they are, however much is in the charger
        val page = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            addView(ScrollView(context).apply { isFillViewport = true; addView(box, FrameLayout.LayoutParams(-1, -1)) }, LinearLayout.LayoutParams(-1, 0, 1f))
            addView(charger, LinearLayout.LayoutParams(-2, -2).apply { gravity = Gravity.CENTER_HORIZONTAL; topMargin = space / 2; bottomMargin = space / 2 })
            addView(version, LinearLayout.LayoutParams(-1, -2))
        }
        list = BatteriesPage(this, link.batteries, link::list, { one.open(it); opened(); showCharger() }, { sets.open(); opened() }, { scan(true, true) }, ::goBack)
        sets = SetPage(this, link.batteries, { one.open(it); opened(); showCharger() }, ::use, { some -> UsedIn.release(this, some) { save(some, it) } }, ::goBack)
        fleet = FleetPage(this, link.batteries, link::list, { list.shown }, { list.open(it); fleet.run(false); opened() }, { one.open(it); opened(); showCharger() }, ::goBack)
        one = BatteryPage(this, link::battery, { d, c -> curves.open(d, c); opened() }, { curves.open(it); opened() }, ::use, ::goBack)
        curves = CurvePage(this, link::curve, ::about, ::goBack)
        settings = SettingsPage(this, link, { if (it) allowNotices(); Listener.follow(this) }, ::remove, { scan(false) }, ::goBack)
        setContentView(FrameLayout(this).apply {
            listOf(page, fleet, list, sets, one, curves, settings).forEach { addView(it, FrameLayout.LayoutParams(-1, -1)) }
            addView(scanner)
            setOnApplyWindowInsetsListener { v, i -> i.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.ime()).let { v.setPadding(it.left, it.top, it.right, it.bottom) }; i }
        })
        // dark clock and symbols at the top on a light background
        val night = resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES
        val bars = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
        window.insetsController?.setSystemBarsAppearance(if (night) 0 else bars, bars)
        onBackPressedDispatcher.addCallback(this, back)
        if (Build.VERSION.SDK_INT >= 37) requestPermissions(arrayOf(Manifest.permission.ACCESS_LOCAL_NETWORK), LOCAL)
        else if (link.paired && link.background) allowNotices()
        if (state == null) wished(intent)
    }

    override fun onNewIntent(intent: Intent) { super.onNewIntent(intent); wished(intent) }

    /** From a notification straight to the camera, or to the batteries that should be measured. */
    private fun wished(i: Intent) {
        if (!link.paired) return
        if (i.action == SCAN) scan(true)
        if (i.action == BATTERY) {
            curves.close(); one.close(); settings.close()
            val no = i.getIntExtra(NUMBER, 0)
            val slot = link.charger()?.charger?.slots?.find { it.no == no }
            if (slot != null) about(slot)?.invoke() else numbered(no)?.let(one::open)
            opened(); showCharger()
        }
        if (i.action == DUE) {
            // nothing may lie over the list
            curves.close(); one.close(); sets.close(); settings.close()
            list.open(Filter(active = true, measure = true, soon = true)); fleet.run(false); opened()
        }
    }

    /** Two computers can have given the same number to different batteries: then it isn't clear which one. */
    private fun numbered(no: Int) = link.batteries.all.filter { it.no == no }.singleOrNull()

    /** The id of the battery in this slot. Programs before don't say it. */
    private fun id(s: Slot) = s.id.ifEmpty { s.no?.let(::numbered)?.id }

    /** Opens the page of the battery in this slot. Null: nobody knows which one it is, or the page lies behind this one. */
    private fun about(s: Slot): (() -> Unit)? {
        val id = id(s)?.takeIf { it != one.id } ?: return null
        return {
            curves.close()
            link.batteries.all.find { it.id == id }?.let(one::open) ?: one.open(id, s)
            opened(); showCharger()
        }
    }

    private fun allowNotices() {
        if (checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), NOTICES)
    }

    private val back = object : OnBackPressedCallback(false) { override fun handleOnBackPressed() = goBack() }

    /** Is something over the first page? Then the back button closes that and not the app. */
    private fun opened() { back.isEnabled = scanner.visibility == View.VISIBLE || curves.what != null || one.id != null || sets.shown || list.shown || fleet.shown || settings.shown }

    private fun goBack() {
        when {
            scanner.visibility == View.VISIBLE -> scanned()
            settings.shown -> settings.close()
            curves.what != null -> curves.close()
            one.id != null -> one.close()
            sets.shown -> sets.close()
            // the page Fleet can be behind the list: it goes on there
            list.shown -> { list.close(); fleet.run(true) }
            else -> fleet.close()
        }
        opened()
    }

    private fun tell(text: String) = Toast.makeText(this, text, Toast.LENGTH_LONG).show()
    private val unanswered = Runnable { tell("${Page.SILENT} Look there whether it was saved.") }

    /** Waits for the list: somebody came from the charger and has never opened it. */
    private var wanted: String? = null

    private fun use(id: String) {
        val b = link.batteries.all.find { it.id == id }
        if (b != null) return use(listOf(b))
        val problem = link.list()
        if (problem != null) tell(problem) else wanted = id
    }

    /** What these batteries are used in. */
    private fun use(some: List<Battery>) = UsedIn.ask(this, some, link.batteries.all) { save(some, it) }

    private fun save(some: List<Battery>, place: String) {
        val problem = link.place(some, place)
        if (problem != null) tell("Not saved. $problem") else { inside.removeCallbacks(unanswered); inside.postDelayed(unanswered, Page.PATIENCE) }
    }

    private fun listed() {
        list.show(); fleet.show(); sets.show()
        val id = wanted
        wanted = null
        // only if the page is still open
        if (id != null && id == one.id) link.batteries.all.find { it.id == id }?.let { use(listOf(it)) }
    }

    private fun placed(text: String) {
        inside.removeCallbacks(unanswered)
        tell(if (text == "ok") "Saved on the computer" else text)
        // what is shown comes from the computer, also now
        link.list(); one.run(true)
    }

    private fun answer(word: String, text: String) = when (word) {
        "placed" -> placed(text)
        "curve" -> curves.got(text)
        "battery" -> one.got(text)
        else -> listed()
    }

    override fun onStart() {
        super.onStart()
        link.watchers.add(watch)
        link.viewer = ::showCharger
        link.reader = ::answer
        link.use(this)
        link.look(true)
        curves.run(true); one.run(true); list.run(true); fleet.run(true)
        inside.postDelayed(clock, 5000)
        Listener.follow(this)
        show()
    }

    override fun onStop() {
        inside.removeCallbacks(clock); inside.removeCallbacks(unanswered)
        link.viewer = null
        link.reader = null
        curves.run(false); one.run(false); list.run(false); fleet.run(false)
        link.look(false)
        link.watchers.remove(watch); link.leave(this); scanned(); super.onStop()
    }
    override fun onDestroy() { reading.shutdown(); super.onDestroy() }

    private fun show() {
        val paired = link.paired
        big.text = when {
            !paired -> "Batteries"
            link.problem != null -> "Not reachable"
            link.computer != null -> "\u2713 Connected"
            else -> "Waiting for the computer"
        }
        big.setTextColor(if (paired && link.problem == null && link.computer != null) getColor(R.color.good) else plain)
        detail.text = when {
            refused -> "Without the camera the phone can't read the code. You can allow it in the phone's settings."
            link.problem != null -> link.problem
            !paired -> "Pair the phone with the battery manager on your computer. Its window shows a code for this."
            link.computer != null -> link.computer
            link.stranger -> "A computer that isn't paired tried to connect. If it is yours, pair with it in the settings."
            link.vpn -> "A VPN is on. If the computer doesn't find the phone, switch it off for a moment."
            else -> "It connects by itself when it is on and in the same network."
        }
        drawer.visibility = if (paired) View.VISIBLE else View.GONE
        together.visibility = drawer.visibility
        list.connected(link.computer != null)
        fleet.connected(link.computer != null)
        sets.connected(link.computer != null)
        one.connected(link.computer != null)
        charger.visibility = if (paired) View.VISIBLE else View.GONE
        choices.visibility = charger.visibility
        pair.visibility = if (paired) View.GONE else View.VISIBLE
        // the last computer was removed: the first page tells how to go on
        if (!paired) { settings.close(); opened() }
        settings.show()
        val n = link.notes.waiting()
        if (paired && n > 0) detail.append("\n\n${if (n == 1) "1 scan waits" else "$n scans wait"} for the computer")
        if (paired && link.problem == null) {
            link.older.forEach { detail.append("\n\n$it is older than this app. Update it there when nothing is charging.") }
            if (link.old) detail.append("\n\nThis app is older than the program on the computer. Update the app, or some things are missing here.")
        }
        showVersion()
        showCharger()
    }

    /** With a newer one it becomes something to tap. */
    private fun showVersion() {
        val own = "Version ${packageManager.getPackageInfo(packageName, 0).versionName}"
        val newer = link.newer
        version.text = if (newer == null) own else "$own. Version ${newer.first} is out, tap to see what's new"
        version.setTextColor(if (newer == null) plain else getColor(R.color.blue))
        version.alpha = if (newer == null) .85f else 1f
        version.setOnClickListener {
            try { startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(newer?.second))) }
            catch (_: ActivityNotFoundException) { version.text = newer?.second }
        }
        version.isClickable = newer != null
    }

    private fun showCharger() {
        val now = if (link.paired) link.charger() else null
        inside.show(now)
        now?.charger?.slots?.find { it.slot == curves.what }?.let(curves::header)
        one.charger(one.id?.let { open -> now?.takeIf { it.live }?.charger?.slots?.find { id(it) == open } })
        // the charger is more interesting than the connection
        big.textSize = if (now == null) 30f else 20f
        detail.textSize = if (now == null) 18f else 14f
    }

    /** Not without asking: to use it again, somebody has to go to the computer. */
    private fun remove(one: Computers.One) {
        AlertDialog.Builder(this).setTitle("Remove this computer?").setMessage("${SettingsPage.name(one)}\n\nTo use it again, pair with it again.")
            .setPositiveButton("Remove") { _, _ -> link.remove(one.id); Listener.follow(this); show() }
            .setNegativeButton("Cancel", null).show()
    }

    // ---- the camera: the computer's QR code, or the stickers ----
    private fun scan(stickersToo: Boolean, find: Boolean = false) {
        forCharger = stickersToo
        finding = find
        if (checkSelfPermission(Manifest.permission.CAMERA) != PackageManager.PERMISSION_GRANTED) return requestPermissions(arrayOf(Manifest.permission.CAMERA), CAMERA)
        hint.text = if (finding) CLOSE else if (forCharger) OVER else "Point the camera at the code on the computer"
        row = emptyList(); marks.show(emptyList()); done.visibility = View.GONE; other.visibility = View.GONE
        scan = Scan(); val scan = scan; val stickerScan = forCharger
        reader.options = BarcodeReader.Options(formats = if (stickerScan) STICKERS else setOf(BarcodeReader.Format.QR_CODE), tryHarder = true, tryRotate = true)
        scanner.visibility = View.VISIBLE
        back.isEnabled = true
        shine(false)
        camera = LifecycleCameraController(this).apply {
            cameraSelector = CameraSelector.DEFAULT_BACK_CAMERA
            setEnabledUseCases(CameraController.IMAGE_ANALYSIS)
            // the small squares need more than the usual 640 x 480
            imageAnalysisResolutionSelector = ResolutionSelector.Builder().setResolutionStrategy(ResolutionStrategy(Size(2560, 1440), ResolutionStrategy.FALLBACK_RULE_CLOSEST_LOWER_THEN_HIGHER)).build()
            setImageAnalysisAnalyzer(reading) { image ->
                if (stickerScan) {
                    val r = image.cropRect; val lying = image.imageInfo.rotationDegrees % 180 != 0
                    val w = (if (lying) r.height() else r.width()).toFloat()
                    val codes = image.use { runCatching { reader.read(it) }.getOrDefault(emptyList()) }
                    val found = codes.mapNotNull { code ->
                        val p = code.position; val c = listOf(p.topLeft, p.topRight, p.bottomRight, p.bottomLeft)
                        Scan.number(code.text ?: "")?.let { n -> Sticker(n, c.sumOf { it.x } / 4f / w, c.sumOf { it.y } / 4f / w, (p.topRight.x - p.topLeft.x).toFloat(), (p.topRight.y - p.topLeft.y).toFloat()) }
                    }
                    scan.add(found, SystemClock.elapsedRealtime())
                    val live = scan.live; val best = scan.best; val unsure = scan.unsure
                    val strange = if (live.isEmpty()) codes.firstNotNullOfOrNull { it.text?.let(Scan::other) } else null
                    runOnUiThread { seen(live, best, unsure, strange) }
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

    private fun shine(on: Boolean) {
        lit = on
        camera?.enableTorch(on)
        light.text = if (on) "Light off" else "Light on"
    }

    private fun paired(key: ByteArray) {
        if (scanner.visibility != View.VISIBLE) return          // a second picture of the same code
        link.pair(key)
        preview.performHapticFeedback(HapticFeedbackConstants.CONFIRM)
        // the first page tells whether it connects
        settings.close()
        scanned(); show()
        if (link.background) { allowNotices(); Listener.follow(this) }
    }

    private fun seen(live: List<Sticker>, best: List<Int>, unsure: Boolean, strange: String? = null) {
        if (scanner.visibility != View.VISIBLE) return
        marks.show(live)
        if (finding) {
            if (live.size == 1 && live[0].number in best) found(live[0].number)
            else hint.text = if (live.size > 1) "More than one battery. Go closer to the one you want." else strange ?: CLOSE
            return
        }
        if (best.size > row.size) preview.performHapticFeedback(HapticFeedbackConstants.CONFIRM)
        row = best
        done.visibility = if (row.isEmpty()) View.GONE else View.VISIBLE
        other.visibility = if (row.size > 1) View.VISIBLE else View.GONE
        done.text = if (row.size == 1) "Save this one" else "Save these ${row.size}"
        hint.text = when {
            row.size > 1 && unsure -> "Slot 1 first: ${row.joinToString()}\nThe stickers point in different directions. Is this order right?"
            row.isNotEmpty() -> "Slot 1 first: ${row.joinToString()}\nNot saved yet"
            live.isNotEmpty() -> "Hold still ..."
            else -> strange ?: OVER
        }
    }

    private fun found(number: Int) {
        preview.performHapticFeedback(HapticFeedbackConstants.CONFIRM)
        scanned()
        list.find(number.toString())
        // two computers can have given the same number to different batteries: then the list shows them
        numbered(number)?.let(one::open)
        opened(); showCharger()
    }

    private fun keep() {
        if (row.isEmpty()) return
        link.scanned(row)
        Notices.clear(this)
        preview.performHapticFeedback(HapticFeedbackConstants.CONFIRM)
        scanned(); show()
    }

    private fun scanned() {
        shine(false)
        camera?.run { clearImageAnalysisAnalyzer(); unbind() }
        camera = null
        preview.controller = null
        scanner.visibility = View.GONE
        opened()
    }

    override fun onRequestPermissionsResult(code: Int, permissions: Array<String>, results: IntArray) {
        super.onRequestPermissionsResult(code, permissions, results)
        val yes = results.firstOrNull() == PackageManager.PERMISSION_GRANTED
        when (code) {
            CAMERA -> { refused = !yes; if (yes) scan(forCharger, finding) else show() }
            LOCAL -> { link.restart(); if (link.paired && link.background) allowNotices() }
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

    companion object {
        const val SCAN = "app.batterymanager.SCAN"
        const val BATTERY = "app.batterymanager.BATTERY"
        const val NUMBER = "number"
        const val DUE = "app.batterymanager.DUE"
        /** The own stickers are Data Matrix. Label printers often only know the others. */
        private val STICKERS = setOf(BarcodeReader.Format.DATA_MATRIX, BarcodeReader.Format.MICRO_QR_CODE, BarcodeReader.Format.QR_CODE)
        private const val CAMERA = 1
        private const val LOCAL = 2
        private const val NOTICES = 3
        private const val CLOSE = "Point the camera at the sticker of one battery"
        private const val OVER = "Hold the phone over the charger, so that all batteries are in the picture"
        private val ORDER = listOf("1st", "2nd", "3rd", "4th", "5th", "6th")
    }
}
