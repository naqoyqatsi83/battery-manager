package app.batterymanager

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import android.graphics.Typeface
import android.text.format.DateUtils
import android.view.GestureDetector
import android.view.MotionEvent
import android.view.ScaleGestureDetector
import android.view.View
import android.view.ViewConfiguration
import android.widget.LinearLayout
import android.widget.ScrollView
import kotlin.math.abs

/**
 * The curves of the battery in one slot, or of an old charge. The computer has all points and sends some; when somebody
 * looks closely, it is asked again for that part.
 *
 * `about`: opens the page of the battery in the slot; null if there is none, or if it is open already.
 * `ask`: slot or charge, part (null: all of it), and if it is a slot. It answers with `got`. The text is what is wrong, or null.
 */
@SuppressLint("SetTextI18n", "ViewConstructor")
class CurvePage(context: Context, private val ask: (String, Curve.View?, Boolean) -> String?, private val about: (Slot) -> (() -> Unit)?, leave: () -> Unit) : Page(context) {
    private val blue = context.getColor(R.color.blue)
    private val orange = context.getColor(R.color.orange)
    private val green = context.getColor(R.color.good)
    private fun color(c: Curve, i: Int) = when (c.ink(i)) { Curve.Ink.BLUE -> blue; Curve.Ink.ORANGE -> orange; Curve.Ink.GREEN -> green }

    private val title = text(20f).apply { typeface = Typeface.DEFAULT_BOLD }
    private val state = text(14f)
    private val note = text(14f).apply { alpha = .8f; minLines = 2 }
    private val ink = title.currentTextColor
    private val plots = listOf(
        Plot("Voltage", "V", 3, false) { c -> listOf(Line("", c.volts) { i -> color(c, i) }) },
        Plot("Current", "A", 2, true) { c -> listOf(Line("", c.amps) { i -> color(c, i) }) },
        Plot("Capacity", "mAh", 0, true) { listOf(Line("in", it.charged) { blue }, Line("out", it.discharged) { orange }) },
    )
    private val all = button("Whole curve") { look(null) }
    private var go: (() -> Unit)? = null
    private val more = button("All about it") { go?.invoke() }

    /** The slot, or the id of an old charge. Null: the page is closed. */
    var what: String? = null; private set
    /** It is in the charger and still changes. */
    private var live = false
    private var whole: Curve? = null
    /** The last part that was asked for. */
    private var part: Curve? = null
    /** Null: all of it. */
    private var view: Curve.View? = null
    /** The second that was touched. */
    private var touched: Float? = null
    private var problem: String? = null

    init {
        val box = LinearLayout(context).apply { orientation = VERTICAL; setPadding(px(16), px(12), px(16), px(12)) }
        box.addView(title)
        box.addView(state)
        plots.forEach { box.addView(it, LayoutParams(-1, px(168)).apply { topMargin = px(10) }) }
        box.addView(note, LayoutParams(-1, -2).apply { topMargin = px(6) })
        addView(ScrollView(context).apply { addView(box) }, LayoutParams(-1, 0, 1f))
        addView(buttons(button("Back", leave), all, more), LayoutParams(-1, -2))
    }

    private val again = object : Runnable { override fun run() { request(); if (live) postDelayed(this, EVERY) } }
    private val closer = Runnable { request() }
    private val silent = Runnable { if (whole == null) tell(SILENT) }

    fun open(s: Slot) { header(s); open(s.slot, true) }

    fun open(d: Details, c: Details.Charge) {
        title.text = d.title
        go = null; more.visibility = GONE
        state.text = listOf(d.name, "${c.time}: ${c.how}").joinToString("\n")
        open(c.id, false)
    }

    private fun open(what: String, live: Boolean) {
        this.what = what
        this.live = live
        whole = null; part = null; view = null; touched = null; problem = null
        visibility = VISIBLE
        run(true)
        redraw()
    }

    fun close() { what = null; run(false); visibility = GONE }

    /** Only asks while somebody sees it. */
    fun run(on: Boolean) {
        listOf(again, closer, silent).forEach { removeCallbacks(it) }
        if (!on || what == null) return
        postDelayed(silent, PATIENCE)
        again.run()
    }

    fun header(s: Slot) {
        go = about(s)
        more.visibility = if (go == null) GONE else VISIBLE
        title.text = "${s.no?.let { "Battery $it" } ?: "Unknown battery"}, slot ${s.slot}"
        state.text = if (s.empty) "The slot is empty now." else listOf(s.name, "${s.word}, ${s.mah} mAh").filter { it.isNotEmpty() }.joinToString("\n")
    }

    private fun tell(text: String?) { problem = text; redraw() }

    private fun request() {
        val what = what ?: return
        ask(what, view, live)?.let { removeCallbacks(silent); tell(it) }
    }

    /** "<slot or charge> <numbers>" */
    fun got(text: String) {
        if (text.substringBefore(' ') != what) return
        removeCallbacks(silent)
        val c = Curve.read(text.substringAfter(' ', "")) ?: return tell(if (whole == null) if (live) "There is no curve yet." else "There is no curve of this charge." else problem)
        // another battery is in the slot now
        if (whole != null && whole?.id != c.id) { whole = null; part = null; view = null; touched = null }
        if (c.whole) whole = c else part = c
        if (whole == null) request()
        tell(null)
    }

    private fun data(): Curve? = view?.let { v -> part?.takeIf { it.has(v) } } ?: whole

    private fun look(v: Curve.View?) {
        view = v
        // not for every little movement of the fingers
        removeCallbacks(closer)
        postDelayed(closer, 300)
        redraw()
    }

    private fun touch(second: Float?) { touched = second; redraw() }

    private fun redraw() {
        val c = data()
        all.isEnabled = view != null
        val i = touched?.let { c?.nearest(it) }
        note.text = problem ?: when {
            c == null -> "Asking the computer ..."
            i != null -> {
                val then = System.currentTimeMillis() - (c.ago - c.at[i].toLong()) * 1000
                val time = DateUtils.formatDateTime(context, then, DateUtils.FORMAT_SHOW_TIME or if (DateUtils.isToday(then)) 0 else DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_ABBREV_MONTH)
                listOf(Curve.time(c.at[i]), time, c.word(i)).filter { it.isNotEmpty() }.joinToString()
            }
            view != null -> "One finger moves it, a tap reads it. To read along, hold the finger still first."
            else -> "Touch a curve to read it. Two fingers zoom, a double tap shows all of it."
        }
        plots.forEach { it.invalidate() }
    }

    private class Line(val name: String, val values: FloatArray, val color: (Int) -> Int)

    private inner class Plot(private val name: String, private val unit: String, private val digits: Int, private val fromZero: Boolean, private val lines: (Curve) -> List<Line>) : View(context) {
        private val stroke = Paint(Paint.ANTI_ALIAS_FLAG).apply { strokeWidth = 2 * dp; strokeCap = Paint.Cap.ROUND }
        private val grid = Paint().apply { color = ink; alpha = 50; strokeWidth = dp }
        private val scale = resources.displayMetrics.scaledDensity
        private val small = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = ink; alpha = 180; textSize = 12 * scale }
        private val head = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = ink; textSize = 15 * scale; isFakeBoldText = true }
        private val mark = Paint(Paint.ANTI_ALIAS_FLAG).apply { textSize = 12 * scale; isFakeBoldText = true }
        private val tags = Tags(dp, scale)
        private val area = RectF()
        private val slop = ViewConfiguration.get(context).scaledTouchSlop

        private val x0 get() = 46 * dp
        private val x1 get() = width - 8 * dp
        private val y0 get() = 26 * dp
        private val y1 get() = height - 20 * dp

        /** A 9 V block gets only some hundredths of an A. */
        private fun digits(l: Line) = if (unit == "A" && l.values.all { it < .1f }) 3 else digits

        private fun shown(c: Curve) = view ?: Curve.View(0f, maxOf(c.end, 1f))
        private fun second(x: Float): Float? = data()?.let { c -> shown(c).let { (it.from + (x - x0) / (x1 - x0) * (it.to - it.from)).coerceIn(0f, c.end) } }

        private var downX = 0f
        private var downY = 0f
        private var fingers = false
        private var lastX = 0f
        /** Zoomed in, one finger moves the curve. */
        private var moving = false
        private var reading = false
        private var focus = 0f

        private val pinch = ScaleGestureDetector(context, object : ScaleGestureDetector.SimpleOnScaleGestureListener() {
            override fun onScaleBegin(d: ScaleGestureDetector): Boolean { focus = d.focusX; return data() != null }
            override fun onScale(d: ScaleGestureDetector): Boolean {
                val c = data() ?: return false
                val v = shown(c)
                // the fingers can also move the curve
                val move = (focus - d.focusX) / (x1 - x0) * (v.to - v.from) / d.scaleFactor
                look(v.zoom(d.scaleFactor, second(focus) ?: return false, move, c.end))
                focus = d.focusX
                return true
            }
        }).apply { isQuickScaleEnabled = false }
        private val taps = GestureDetector(context, object : GestureDetector.SimpleOnGestureListener() {
            override fun onSingleTapUp(e: MotionEvent): Boolean { if (view != null) touch(second(e.x)); return true }
            override fun onLongPress(e: MotionEvent) {
                if (view == null || fingers || moving) return
                reading = true
                parent.requestDisallowInterceptTouchEvent(true)
                touch(second(e.x))
            }
            override fun onDoubleTap(e: MotionEvent): Boolean { touch(null); look(null); return true }
        })

        @SuppressLint("ClickableViewAccessibility")
        override fun onTouchEvent(e: MotionEvent): Boolean {
            when (e.actionMasked) {
                MotionEvent.ACTION_DOWN -> { downX = e.x; downY = e.y; lastX = e.x; fingers = false; moving = false; reading = view == null; if (reading) touch(second(e.x)) }
                MotionEvent.ACTION_POINTER_DOWN -> { fingers = true; parent.requestDisallowInterceptTouchEvent(true); touch(null) }
                MotionEvent.ACTION_MOVE -> if (!fingers) {
                    // up and down scrolls the page, to the side reads the curve, or moves it
                    if (abs(e.x - downX) > slop && abs(e.x - downX) > abs(e.y - downY)) {
                        parent.requestDisallowInterceptTouchEvent(true)
                        moving = moving || !reading
                    }
                    if (reading) touch(second(e.x)) else if (moving) drag(e.x - lastX)
                    if (moving || reading) lastX = e.x
                }
                MotionEvent.ACTION_CANCEL -> touch(null)
            }
            pinch.onTouchEvent(e)
            taps.onTouchEvent(e)
            return true
        }

        private fun drag(by: Float) {
            val c = data() ?: return
            val v = view ?: return
            look(v.zoom(1f, v.from, -by / (x1 - x0) * (v.to - v.from), c.end))
        }

        override fun onDraw(canvas: Canvas) {
            canvas.drawText("$name, $unit", 0f, 15 * dp, head)
            val c = data() ?: return
            val v = shown(c)
            val some = lines(c)
            val i = touched?.let(c::nearest)
            var x = head.measureText("$name, $unit") + 10 * dp
            fun word(text: String, color: Int) { mark.color = color; mark.textSize = 14 * scale; canvas.drawText(text, x, 15 * dp, mark); x += mark.measureText(text) + 10 * dp }
            val skip = if (fromZero) 0 else c.skip
            some.forEachIndexed { n, l ->
                if (i != null) word("${"%.${digits(l)}f".format(l.values[i])} ${l.name}".trim(), l.color(i))
                else if (l.name.isNotEmpty()) word(l.name, l.color(n))
            }
            if (i == null && skip > 0) word("from %.2f V at the start".format(c.volts.take(skip).min()), blue)

            val points = c.points(v).let { maxOf(it.first, skip)..maxOf(it.last, skip) }
            var low = some.minOf { l -> points.minOf { l.values[it] } }
            var high = some.maxOf { l -> points.maxOf { l.values[it] } }
            if (fromZero) low = 0f
            val room = ((high - low) * .2f).coerceAtLeast(if (unit == "mAh") 10f else .01f)
            high += room
            if (!fromZero) low -= room
            fun px(second: Float) = x0 + (second - v.from) / (v.to - v.from) * (x1 - x0)
            fun py(value: Float) = y1 - (value - low) / (high - low) * (y1 - y0)

            val (values, places) = Curve.values(low, high)
            small.textAlign = Paint.Align.RIGHT
            for (value in values) {
                canvas.drawLine(x0, py(value), x1, py(value), grid)
                canvas.drawText("%.${places}f".format(value), x0 - 6 * dp, py(value) + 4 * dp, small)
            }
            small.textAlign = Paint.Align.CENTER
            for (time in Curve.times(v, 4)) {
                canvas.drawLine(px(time), y0, px(time), y1, grid)
                val half = small.measureText(Curve.time(time)) / 2
                canvas.drawText(Curve.time(time), px(time).coerceIn(half, width - half), height - 5 * dp, small)
            }
            canvas.save()
            canvas.clipRect(x0, y0 - dp, x1 + dp, y1 + dp)
            for (l in some) for (n in points.first until points.last) {
                stroke.color = l.color(n + 1)
                canvas.drawLine(px(c.at[n]), py(l.values[n]), px(c.at[n + 1]), py(l.values[n + 1]), stroke)
            }
            if (i != null) canvas.drawLine(px(c.at[i]), y0, px(c.at[i]), y1, small)
            area.set(x0, y0, x1, y1)
            tags.begin()
            val inView = points.filter { c.at[it] in v.from..v.to }
            for (l in some) marks(canvas, l, inView, { px(c.at[it]) }, ::py)
            if (i != null) for (l in some) { stroke.color = l.color(i); canvas.drawCircle(px(c.at[i]), py(l.values[i]), 4 * dp, stroke) }
            canvas.restore()
        }

        /** The highest and the lowest value. A zero says nothing. */
        private fun marks(canvas: Canvas, l: Line, seen: List<Int>, px: (Int) -> Float, py: (Float) -> Float) {
            if (seen.isEmpty()) return
            val high = seen.maxBy { l.values[it] }
            val low = seen.minBy { l.values[it] }
            val texts = listOf(high to true, low to false).map { (i, up) -> Triple(i, up, "%.${digits(l)}f".format(l.values[i])) }
                .distinctBy { it.third }.filter { (_, _, t) -> t.any { it in '1'..'9' } }
            for ((i, up, t) in texts) tags.draw(canvas, area, px(i), py(l.values[i]), t, l.color(i), up)
        }
    }

    private companion object {
        /** The curves grow slowly. */
        const val EVERY = 10_000L
    }
}
