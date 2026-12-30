package app.batterymanager

import android.annotation.SuppressLint
import android.content.Context
import android.content.res.Configuration
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.text.TextUtils
import android.text.format.DateUtils
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.widget.LinearLayout
import android.widget.ScrollView
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.hypot

/**
 * How all batteries together are doing. `ask`: for a new list; the text is what is wrong, or null. `covered`: the list lies over
 * this page and asks itself. `open`: the list with these batteries. `choose`: one battery.
 */
@SuppressLint("SetTextI18n", "ViewConstructor")
class FleetPage(
    context: Context, private val batteries: Batteries, private val ask: () -> String?, private val covered: () -> Boolean,
    private val open: (Filter) -> Unit, private val choose: (Battery) -> Unit, leave: () -> Unit,
) : Page(context) {
    private val state = text(14f).apply { setPadding(px(4), 0, px(4), px(8)); alpha = .8f }
    private val plain = state.currentTextColor
    private val grey = faded(plain, 110)
    private val box = LinearLayout(context).apply { orientation = VERTICAL }
    private val scroll = ScrollView(context)
    private val night = resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES
    private var connected = false
    private var problem: String? = null
    /** What is shown now: it is only made again when there is another list. */
    private var made: List<Battery>? = null
    private val again = object : Runnable { override fun run() { problem = ask(); show(); postDelayed(this, EVERY) } }
    val shown get() = visibility == VISIBLE

    init {
        val all = LinearLayout(context).apply { orientation = VERTICAL; setPadding(px(16), px(12), px(16), px(12)) }
        all.addView(write("Fleet", 24f, true).apply { setPadding(px(4), 0, px(4), 0) })
        all.addView(state)
        all.addView(box, LayoutParams(-1, -2))
        addView(scroll.apply { addView(all) }, LayoutParams(-1, 0, 1f))
        addView(buttons(button("Back", leave)), LayoutParams(-1, -2))
    }

    fun open() { visibility = VISIBLE; scroll.scrollTo(0, 0); run(true); show() }
    fun close() { run(false); visibility = GONE }

    /** Only asks while somebody sees it. */
    fun run(on: Boolean) {
        removeCallbacks(again)
        if (on && shown && !covered()) again.run()
    }

    fun connected(on: Boolean) {
        if (on == connected) return
        connected = on
        run(true)
    }

    fun show() {
        if (!shown) return
        val t = batteries.time
        val time = if (t == 0L) "" else DateUtils.formatDateTime(context, t, DateUtils.FORMAT_SHOW_TIME or if (DateUtils.isToday(t)) 0 else DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_ABBREV_MONTH)
        state.text = when {
            problem != null -> listOf(problem, if (time.isEmpty()) "" else "This is how it was at $time").filter { !it.isNullOrEmpty() }.joinToString("\n")
            time.isEmpty() -> "Asking the computer ..."
            batteries.all.isEmpty() -> "No batteries yet."
            else -> "All your batteries together. Tap something to see which ones they are."
        }
        state.setTextColor(if (problem == null) plain else context.ink("orange") ?: plain)
        val all = batteries.all
        if (all === made) return
        made = all
        box.removeAllViews()
        val f = Fleet(all)
        if (f.count > 0) fill(f)
    }

    private fun fill(f: Fleet) {
        fun of(h: Health) = f.health.getValue(h)
        fun by(h: Health) = Filter(health = h, active = true)
        box.addView(number("Batteries", f.count, if (f.retired > 0) "and ${f.retired} retired" else "in use or waiting", null, Filter(active = true)), LayoutParams(-1, -2).apply { topMargin = px(10) })
        pair(
            number("Good", of(Health.GOOD), "${Fleet.share(of(Health.GOOD), f.measured)} of the measured", ink(Health.GOOD), by(Health.GOOD)),
            number("Weak", of(Health.WEAK), "${Fleet.share(of(Health.WEAK), f.measured)} of the measured", ink(Health.WEAK), by(Health.WEAK)),
        )
        pair(
            number("Worn out", of(Health.WORN), "${Fleet.share(of(Health.WORN), f.measured)} of the measured", ink(Health.WORN), by(Health.WORN)),
            number("To measure", of(Health.UNKNOWN) + f.again, when {
                f.again == 0 -> "${f.measured} of ${f.possible} are measured"
                of(Health.UNKNOWN) == 0 -> "measured long ago"
                else -> "${of(Health.UNKNOWN)} new, ${f.again} again"
            }, grey, Filter(active = true, measure = true)),
        )
        if (f.possible > 0) card("Health").apply {
            addView(Bar(Health.entries.map { of(it) to ink(it) }), LayoutParams(-1, px(20)).apply { topMargin = px(6); bottomMargin = px(6) })
            for (h in Health.entries) addView(legend(ink(h), listOf(h.word, h.limits).filter { it.isNotEmpty() }.joinToString(), of(h), null, if (of(h) > 0) by(h) else null))
        }
        cake("Sizes", f.sizes) { Filter(setOf(it.name), active = true) }
        cake("Vendors", f.vendors) { if (it.place == null) Filter(others = f.small, active = true) else Filter(vendor = it.name, active = true) }.apply {
            if (f.others.isNotEmpty()) addView(write("Others: ${f.others.joinToString()}", 13f).apply { alpha = FADED; setPadding(0, px(8), 0, 0) })
        }
        card("Types, the best first").apply {
            f.kinds.forEach { addView(kind(it), LayoutParams(-1, -2)) }
            addView(write("Age and use count as much as the type, and one or two measured batteries say little about the others.", 13f).apply { alpha = FADED; setPadding(0, px(8), 0, 0) })
        }
        card("Every single one").apply { f.wall.forEach { (size, some) -> wall(this, size, some) } }
    }

    // ---- the parts ----

    private fun write(what: String, size: Float, bold: Boolean = false) = text(size).apply { text = what; if (bold) typeface = Typeface.DEFAULT_BOLD }
    private fun ink(h: Health) = context.ink(h.ink) ?: grey
    private fun part(place: Int?) = place?.let { (if (night) DARK else LIGHT)[it] } ?: 0xFF8C8C8C.toInt()

    private fun dot(color: Int) = View(context).apply { background = GradientDrawable().apply { setColor(color); cornerRadius = 3 * dp } }

    private fun card(title: String) = LinearLayout(context).apply {
        orientation = VERTICAL
        background = GradientDrawable().apply { setColor(faded(plain, 16)); cornerRadius = 14 * dp }
        setPadding(px(14), px(12), px(14), px(12))
        addView(write(title, 16f, true))
    }.also { box.addView(it, LayoutParams(-1, -2).apply { topMargin = px(10) }) }

    private fun pair(a: View, b: View) = box.addView(LinearLayout(context).apply {
        addView(a, LayoutParams(0, -1, 1f).apply { marginEnd = px(5) })
        addView(b, LayoutParams(0, -1, 1f).apply { marginStart = px(5) })
    }, LayoutParams(-1, -2).apply { topMargin = px(10) })

    private fun number(name: String, n: Int, more: String, color: Int?, filter: Filter) = LinearLayout(context).apply {
        orientation = VERTICAL
        background = surface(faded(plain, 16), plain, 14)
        setPadding(px(14), px(10), px(14), px(10))
        addView(LinearLayout(context).apply {
            gravity = Gravity.CENTER_VERTICAL
            if (color != null) addView(dot(color), LayoutParams(px(10), px(10)).apply { marginEnd = px(7) })
            addView(write(name, 14f).apply { alpha = .8f })
        })
        addView(write(n.toString(), 30f, true))
        addView(write(more, 13f).apply { alpha = FADED })
        if (n > 0) setOnClickListener { open(filter) }
    }

    /** What a color is. With a filter it can be tapped. */
    private fun legend(color: Int, name: String, n: Int, share: String?, filter: Filter?) = LinearLayout(context).apply {
        gravity = Gravity.CENTER_VERTICAL
        minimumHeight = px(40)
        addView(dot(color), LayoutParams(px(12), px(12)).apply { marginEnd = px(9) })
        addView(write(name, 15f).apply { maxLines = 1; ellipsize = TextUtils.TruncateAt.END }, LayoutParams(0, -2, 1f))
        addView(write(n.toString(), 15f, true), LayoutParams(-2, -2).apply { marginStart = px(8) })
        if (share != null) addView(write(share, 14f).apply { alpha = FADED; gravity = Gravity.END; minWidth = px(44) })
        if (filter != null) { background = surface(0, plain, 8); setOnClickListener { open(filter) } }
    }

    private fun cake(title: String, slices: List<Slice>, filter: (Slice) -> Filter?): LinearLayout {
        val total = slices.sumOf { it.count }
        return card(title).apply {
            addView(LinearLayout(context).apply {
                gravity = Gravity.CENTER_VERTICAL
                addView(Cake(slices) { s -> filter(s)?.let(open) }, LayoutParams(px(130), px(130)).apply { marginEnd = px(14) })
                addView(LinearLayout(context).apply {
                    orientation = VERTICAL
                    slices.forEach { addView(legend(part(it.place), it.name, it.count, Fleet.share(it.count, total), filter(it)), LayoutParams(-1, -2)) }
                }, LayoutParams(0, -2, 1f))
            }, LayoutParams(-1, -2).apply { topMargin = px(6) })
        }
    }

    private fun kind(k: Kind) = LinearLayout(context).apply {
        orientation = VERTICAL
        background = surface(0, plain, 8)
        setPadding(0, px(8), 0, px(8))
        val middle = k.middle
        val color = middle?.let { ink(if (it >= 80) Health.GOOD else if (it >= 60) Health.WEAK else Health.WORN) } ?: grey
        addView(LinearLayout(context).apply {
            addView(write(k.name, 15f), LayoutParams(0, -2, 1f))
            if (middle != null) addView(write(Fleet.percent(middle), 16f, true), LayoutParams(-2, -2).apply { marginStart = px(8) })
        })
        val measured = when {
            !k.possible -> "${k.count}, not for this charger"
            middle == null -> "${k.count}, not measured yet"
            else -> "${k.parts.size} of ${k.count} measured"
        }
        addView(LinearLayout(context).apply {
            addView(write("${k.about}, $measured", 13f).apply { alpha = FADED }, LayoutParams(0, -2, 1f))
            if (k.parts.size > 1) addView(write("${k.parts.first().toInt()} to ${Fleet.percent(k.parts.last())}", 13f).apply { alpha = FADED }, LayoutParams(-2, -2).apply { marginStart = px(8) })
        })
        if (middle != null) addView(Range(k.parts, middle, color), LayoutParams(-1, px(14)).apply { topMargin = px(5) })
        setOnClickListener { open(Filter(kind = k.key, active = true)) }
    }

    private fun wall(card: LinearLayout, size: String, some: List<Battery>) {
        card.addView(write(size, 13f).apply { alpha = FADED; setPadding(0, px(8), 0, px(2)) })
        for (row in some.chunked(COLUMNS)) card.addView(LinearLayout(context).apply {
            for (i in 0 until COLUMNS) addView(row.getOrNull(i)?.let(::tile) ?: View(context), LayoutParams(0, -2, 1f).apply { setMargins(px(2), px(2), px(2), px(2)) })
        }, LayoutParams(-1, -2))
    }

    private fun tile(b: Battery) = LinearLayout(context).apply {
        orientation = VERTICAL
        gravity = Gravity.CENTER
        minimumHeight = px(48)
        val color = b.state?.let(::ink) ?: grey
        val known = b.part != null
        background = surface(faded(color, if (known) 60 else 20), plain, 8, color)
        setPadding(0, px(4), 0, px(4))
        fun line(what: String, size: Float, bold: Boolean) = addView(write(what, size, bold).apply { gravity = Gravity.CENTER; maxLines = 1 })
        line(b.no.toString(), 14f, true)
        line(if (known) b.health else "?", 11f, false)
        contentDescription = "Battery ${b.no}, ${b.health.ifEmpty { Health.UNKNOWN.word }}"
        setOnClickListener { choose(b) }
    }

    private fun paint(ink: Int) = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = ink }

    /** Parts next to each other, as wide as they are many. */
    private inner class Bar(private val parts: List<Pair<Int, Int>>) : View(context) {
        private val shown = parts.filter { it.first > 0 }
        private val paints = shown.map { paint(it.second) }
        override fun onDraw(canvas: Canvas) {
            val gap = 2 * dp
            val room = width - gap * (shown.size - 1)
            val total = shown.sumOf { it.first }
            var x = 0f
            shown.forEachIndexed { i, (n, _) ->
                val w = room * n / total
                canvas.drawRoundRect(x, 0f, x + w, height.toFloat(), 4 * dp, 4 * dp, paints[i])
                x += w + gap
            }
        }
    }

    /** From the worst to the best, on a line from 0 to 100 %, with a mark in the middle. */
    private inner class Range(private val parts: List<Double>, private val middle: Double, color: Int) : View(context) {
        private val line = paint(faded(plain, 35))
        private val band = paint(faded(color, 140))
        private val mark = paint(color)
        override fun onDraw(canvas: Canvas) {
            fun x(p: Double) = (width * p / 100).toFloat().coerceIn(2 * dp, width - 2 * dp)
            val y = height / 2f; val half = 3 * dp
            canvas.drawRoundRect(0f, y - half, width.toFloat(), y + half, half, half, line)
            canvas.drawRoundRect(x(parts.first()) - 2 * dp, y - half, x(parts.last()) + 2 * dp, y + half, half, half, band)
            canvas.drawRoundRect(x(middle) - 2 * dp, 0f, x(middle) + 2 * dp, height.toFloat(), 2 * dp, 2 * dp, mark)
        }
    }

    /** With a hole, and in it how many there are. What the parts are stands next to it. */
    private inner class Cake(private val slices: List<Slice>, private val tap: (Slice) -> Unit) : View(context) {
        private val total = slices.sumOf { it.count }
        private val thick = 24 * dp
        private val paints = slices.map { s -> paint(part(s.place)).apply { style = Paint.Style.STROKE; strokeWidth = thick } }
        private val ink = paint(plain).apply { textAlign = Paint.Align.CENTER; textSize = 24 * dp; isFakeBoldText = true }
        private val area = RectF()
        private var down: Slice? = null
        private val radius get() = (minOf(width, height) - thick) / 2

        init { importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO }

        override fun onDraw(canvas: Canvas) {
            val x = width / 2f; val y = height / 2f
            area.set(x - radius, y - radius, x + radius, y + radius)
            var from = -90f
            slices.forEachIndexed { i, s ->
                val sweep = 360f * s.count / total
                // a small gap between the parts, but a thin one is still seen
                val gap = if (slices.size > 1) minOf(2f, sweep / 3) else 0f
                canvas.drawArc(area, from + gap / 2, sweep - gap, false, paints[i])
                from += sweep
            }
            canvas.drawText(total.toString(), x, y - (ink.ascent() + ink.descent()) / 2, ink)
        }

        private fun at(e: MotionEvent): Slice? {
            val x = e.x - width / 2f; val y = e.y - height / 2f
            if (abs(hypot(x, y) - radius) > thick) return null
            return Fleet.under(slices, ((atan2(x, -y) / (2 * Math.PI) + 1) % 1).toFloat())
        }

        @SuppressLint("ClickableViewAccessibility")
        override fun onTouchEvent(e: MotionEvent): Boolean {
            when (e.actionMasked) {
                MotionEvent.ACTION_DOWN -> { down = at(e); return down != null }
                MotionEvent.ACTION_UP -> { down?.takeIf { it === at(e) }?.let(tap); down = null }
                // the page is scrolled
                MotionEvent.ACTION_CANCEL -> down = null
            }
            return true
        }
    }

    private companion object {
        const val EVERY = 30_000L
        const val COLUMNS = 6
        const val FADED = .7f
        /** The same as in the window: none of the colors that say how good something is, and also color-blind people can tell neighbours apart. */
        val LIGHT = listOf(0xFF257DE0, 0xFFF2A600, 0xFF00B894, 0xFF6A4CE2, 0xFFEE7FAC).map { it.toInt() }
        val DARK = listOf(0xFF338CED, 0xFFD28E05, 0xFF00A888, 0xFF9887EF, 0xFFE24D8B).map { it.toInt() }
    }
}
