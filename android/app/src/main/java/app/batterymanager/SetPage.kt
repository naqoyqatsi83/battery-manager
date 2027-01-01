package app.batterymanager

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.text.format.DateUtils
import android.view.Gravity
import android.view.View
import android.widget.CheckBox
import android.widget.HorizontalScrollView
import android.widget.LinearLayout
import android.widget.ScrollView
import kotlin.math.roundToInt

/** For a device that needs several batteries: some that fit together. The list behind this page asks for news. `choose`: one battery. */
@SuppressLint("SetTextI18n", "ViewConstructor")
class SetPage(context: Context, private val batteries: Batteries, private val choose: (Battery) -> Unit, private val take: (List<Battery>) -> Unit, private val release: (List<Battery>) -> Unit, leave: () -> Unit) : Page(context) {
    private val plain = text(14f).currentTextColor
    private val sizes = LinearLayout(context)
    private val counts = LinearLayout(context)
    private val used = CheckBox(context)
    private val results = LinearLayout(context).apply { orientation = VERTICAL }
    private val scroll = ScrollView(context)
    private var size = SIZES[0]
    private var count = 2
    private var connected = false
    /** What is shown now: it is only made again when that changes. */
    private var made: Any? = null
    val shown get() = visibility == VISIBLE

    init {
        val head = LinearLayout(context).apply { orientation = VERTICAL; setPadding(px(16), px(12), px(16), 0) }
        head.addView(write("Find a set", 24f, true).apply { setPadding(px(4), 0, px(4), 0) })
        head.addView(write("In a device with several batteries the weakest one is empty first, and the others can damage it. These hold about the same.", 14f).apply { alpha = .8f; setPadding(px(4), 0, px(4), px(8)) })
        head.addView(line(sizes))
        head.addView(line(counts), LayoutParams(-1, -2).apply { topMargin = px(8) })
        used.text = "Also those that are used in something"
        used.textSize = 16f
        used.minimumHeight = px(48)
        used.setOnClickListener { show() }
        head.addView(used)
        addView(head, LayoutParams(-1, -2))
        results.setPadding(px(16), 0, px(16), px(12))
        scroll.addView(results)
        addView(scroll, LayoutParams(-1, 0, 1f))
        addView(buttons(button("Back", leave)), LayoutParams(-1, -2))
    }

    private fun write(what: String, size: Float, bold: Boolean = false) = text(size).apply { text = what; if (bold) typeface = Typeface.DEFAULT_BOLD }

    private fun line(inside: LinearLayout) = HorizontalScrollView(context).apply { isHorizontalScrollBarEnabled = false; addView(inside) }

    fun open() {
        size = Sets.usual(batteries.all)
        count = 2
        used.isChecked = false
        visibility = VISIBLE
        scroll.scrollTo(0, 0)
        show()
    }

    fun close() { visibility = GONE }

    fun connected(on: Boolean) { if (on != connected) { connected = on; show() } }

    fun show() {
        if (!shown) return
        val all = batteries.all
        val now = listOf(all, size, count, used.isChecked, connected)
        if (now == made) return
        made = now
        sizes.removeAllViews()
        for (s in SIZES) if (s == size || all.any { it.size == s }) add(sizes, s, s == size) { size = s }
        counts.removeAllViews()
        for (n in listOf(2, 3, 4, 5, 6, 8, 10)) add(counts, n.toString(), n == count) { count = n }
        results.removeAllViews()
        fill(all)
    }

    private fun add(to: LinearLayout, name: String, on: Boolean, action: () -> Unit) =
        to.addView(chip(name, on, plain) { action(); scroll.scrollTo(0, 0); show() }, LayoutParams(-2, -2).apply { marginEnd = px(8) })

    private fun fill(all: List<Battery>) {
        val left = Sets.left(all, size)
        val fits = Sets.find(all, size, count, used.isChecked)
        if (fits.isEmpty()) {
            val n = left.free + if (used.isChecked) left.used else 0
            val free = if (used.isChecked) "" else " and free"
            tell(when {
                n >= count -> "There aren't $count of the same technology."
                n == 0 -> "No $size battery is measured$free."
                n == 1 -> "Only 1 $size battery is measured$free."
                else -> "Only $n $size batteries are measured$free."
            }, "orange")
        }
        fits.forEach { results.addView(card(it), LayoutParams(-1, -2).apply { topMargin = px(10) }) }
        val out = listOfNotNull(
            if (left.unknown > 0) "${left.unknown} not measured yet" else null,
            if (left.used > 0 && !used.isChecked) "${left.used} used in something" else null,
        )
        if (out.isNotEmpty()) tell("Left out: ${out.joinToString()}.", "")
        if (fits.isNotEmpty()) tell("\"Take them\" says what they are used in. Then they aren't suggested again.", "")
        val t = batteries.time
        if (!connected && t > 0) {
            val at = DateUtils.formatDateTime(context, t, DateUtils.FORMAT_SHOW_TIME or if (DateUtils.isToday(t)) 0 else DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_ABBREV_MONTH)
            tell("$AWAY This is how it was at $at.", "orange")
        }
    }

    private fun tell(what: String, color: String) = results.addView(write(what, 14f).apply {
        setPadding(px(4), px(10), px(4), 0)
        val ink = context.ink(color)
        if (ink == null) alpha = .8f else setTextColor(ink)
    })

    private fun card(f: Fit): View {
        val card = LinearLayout(context)
        card.orientation = VERTICAL
        card.background = GradientDrawable().apply { setColor(faded(plain, 16)); cornerRadius = 14 * dp }
        card.setPadding(px(14), px(12), px(14), px(12))
        for (some in f.all.chunked(4)) {
            val row = LinearLayout(context)
            for (b in some) row.addView(number(b), LayoutParams(-2, -2).apply { marginEnd = px(8); bottomMargin = px(8) })
            card.addView(row)
        }
        val (color, word) = when {
            f.apart <= Sets.GOOD -> "green" to "they fit well"
            f.apart <= Sets.FAIR -> "orange" to "still all right"
            else -> "red" to "too far apart, better don't use them together"
        }
        card.addView(write("${(f.apart * 100).roundToInt()} % apart, $word", 15f).apply { context.ink(color)?.let(::setTextColor) })
        card.addView(write("${f.low.roundToInt()} to ${f.high.roundToInt()} mAh, ${f.all.map { it.name }.distinct().joinToString(" and ")}", 14f).apply { alpha = .8f })
        val places = f.all.map { it.place }.filter { it.isNotEmpty() }.distinct()
        if (places.isNotEmpty()) card.addView(write("now in: ${places.joinToString()}", 14f).apply { context.ink("blue")?.let(::setTextColor) })
        if (connected) card.addView(LinearLayout(context).apply {
            addView(button("Take them") { take(f.all) }, LayoutParams(-2, -2).apply { marginEnd = px(8) })
            if (places.isNotEmpty()) addView(button("Release") { release(f.all) }, LayoutParams(-2, -2))
        }, LayoutParams(-1, -2).apply { topMargin = px(10) })
        return card
    }

    /** A tap opens the battery. */
    private fun number(b: Battery): View {
        val t = write(b.no.toString(), 20f, true)
        t.gravity = Gravity.CENTER
        t.minWidth = px(64)
        t.setPadding(px(10), px(8), px(10), px(8))
        t.background = surface(faded(plain, 20), plain, 10)
        t.setOnClickListener { choose(b) }
        return t
    }
}
