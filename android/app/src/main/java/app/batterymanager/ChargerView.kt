package app.batterymanager

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Typeface
import android.text.format.DateUtils
import android.view.Gravity
import android.view.View
import android.widget.LinearLayout
import android.widget.TextView

/** What is in the charger: a line for every battery. A tap on one opens its curves. */
@SuppressLint("SetTextI18n", "ViewConstructor")
class ChargerView(context: Context, private val open: (Slot) -> Unit) : LinearLayout(context) {
    private val dp = resources.displayMetrics.density
    private fun px(x: Int) = (x * dp).toInt()
    private fun text(size: Float) = TextView(context).apply { textSize = size }

    private val title = text(16f).apply { gravity = Gravity.CENTER }
    // before the rows: they need it
    private val plain = title.currentTextColor
    private val why = text(14f).apply { alpha = DIM; gravity = Gravity.CENTER }
    private val rows = List(6) { Row() }
    private val empty = text(14f).apply { alpha = DIM; gravity = Gravity.CENTER }
    private val tip = text(14f).apply { alpha = DIM; gravity = Gravity.CENTER; text = "Tap a battery to see its curves" }

    init {
        orientation = VERTICAL
        addView(title, LayoutParams(-1, -2).apply { bottomMargin = px(4) })
        addView(why, LayoutParams(-1, -2))
        rows.forEach { addView(it, LayoutParams(-1, -2).apply { topMargin = px(12) }) }
        addView(empty, LayoutParams(-1, -2).apply { topMargin = px(12) })
        addView(tip, LayoutParams(-1, -2).apply { topMargin = px(6) })
    }

    private fun ink(name: String) = context.ink(name) ?: context.getColor(R.color.blue)

    fun show(s: Chargers.Shown?) {
        visibility = if (s == null) GONE else VISIBLE
        if (s == null) return
        val full = s.charger.slots.filter { !it.empty }
        val time = s.charger.heard?.let {
            DateUtils.formatDateTime(context, it, DateUtils.FORMAT_SHOW_TIME or if (DateUtils.isToday(it)) 0 else DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_ABBREV_MONTH)
        }
        title.text = s.title(time.orEmpty())
        why.text = s.why()
        why.visibility = if (s.live) GONE else VISIBLE
        rows.forEachIndexed { i, r -> r.show(full.getOrNull(i), s.live, s.connected) }
        val free = s.charger.slots.filter { it.empty }.map { it.slot }
        empty.visibility = if (free.isEmpty() || full.isEmpty()) GONE else VISIBLE
        empty.text = "Empty: ${free.joinToString()}"
        tip.visibility = if (full.isEmpty() || !s.connected) GONE else VISIBLE
    }

    private inner class Row : LinearLayout(context) {
        private val battery = Battery()
        private val number = text(20f).apply { typeface = Typeface.DEFAULT_BOLD }
        private val where = text(14f).apply { alpha = DIM }
        private val label = text(14f).apply { alpha = DIM }
        private val state = text(16f)
        private val next = text(14f)
        private val numbers = text(14f)
        private val gentle = text(14f)
        private val warn = text(14f).apply { typeface = Typeface.DEFAULT_BOLD }

        init {
            orientation = HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            val touch = context.obtainStyledAttributes(intArrayOf(android.R.attr.selectableItemBackground))
            background = touch.getDrawable(0)
            touch.recycle()
            addView(battery, LayoutParams(px(44), px(78)).apply { marginEnd = px(12) })
            addView(LinearLayout(context).apply {
                orientation = VERTICAL
                listOf(number, where, label, state, next, numbers, gentle, warn).forEach { addView(it) }
            }, LayoutParams(0, -2, 1f))
        }

        private fun put(t: TextView, text: String) { t.text = text; t.visibility = if (text.isEmpty()) GONE else VISIBLE }

        fun show(s: Slot?, live: Boolean, connected: Boolean) {
            visibility = if (s == null) GONE else VISIBLE
            if (s == null) return
            // the computer has the curves
            setOnClickListener { open(s) }
            isClickable = connected
            // what isn't true any more must not look as if it were: paler, and without colors
            alpha = if (live) 1f else .5f
            fun ink(name: String) = if (live) this@ChargerView.ink(name) else plain
            number.text = s.no?.toString() ?: "Which battery?"
            put(where, listOf("Slot ${s.slot}", s.name, s.place).filter { it.isNotEmpty() }.joinToString())
            put(label, s.label)
            put(state, "${s.word}, ${s.mah} mAh")
            state.setTextColor(ink(s.color))
            put(next, s.next(live))
            put(numbers, s.numbers())
            numbers.setTextColor(if (s.fast) ink("orange") else plain)
            numbers.alpha = if (s.fast) 1f else DIM
            // about the current, so only as long as it flows
            put(gentle, if (live) s.tip else "")
            gentle.setTextColor(ink("orange"))
            put(warn, s.warn)
            warn.setTextColor(ink(if (s.danger) "red" else "orange"))
            battery.show(s.size, s.level, ink(s.color))
        }
    }

    /** As wide and as high as it is compared with the others, more or less. All take the same room, so that the texts stay in line. */
    private inner class Battery : View(context) {
        private var size = ""
        private var level = 0
        private val line = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = plain; alpha = 150; style = Paint.Style.STROKE; strokeWidth = 2 * dp }
        private val cap = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = plain; alpha = 150 }
        private val fill = Paint(Paint.ANTI_ALIAS_FLAG)

        fun show(what: String, percent: Int, ink: Int) { size = what; level = percent; fill.color = ink; invalidate() }

        override fun onDraw(canvas: Canvas) {
            val (wide, high) = when (size) { "AAA" -> 18 to 60; "C" -> 35 to 67; "D" -> 43 to 78; "9V" -> 34 to 63; else -> 23 to 67 }
            val w = wide * dp; val h = high * dp; val top = 5 * dp
            canvas.translate((width - w) / 2, (height - h) / 2)
            // a 9 V block has both poles at the top
            for ((from, to) in if (size == "9V") listOf(.14f to .39f, .61f to .86f) else listOf(.3f to .7f)) canvas.drawRoundRect(w * from, 0f, w * to, top + dp, dp, dp, cap)
            canvas.drawRoundRect(dp, top + dp, w - dp, h - dp, 6 * dp, 6 * dp, line)
            val room = h - top - 8 * dp
            if (level > 0) canvas.drawRoundRect(4 * dp, h - 4 * dp - room * level / 100, w - 4 * dp, h - 4 * dp, 3 * dp, 3 * dp, fill)
        }
    }

    private companion object { const val DIM = .7f }
}
