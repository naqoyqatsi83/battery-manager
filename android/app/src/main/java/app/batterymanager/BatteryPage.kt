package app.batterymanager

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Typeface
import android.text.SpannableStringBuilder
import android.text.Spanned
import android.text.style.ForegroundColorSpan
import android.view.Gravity
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TableLayout
import android.widget.TableRow

/** One battery: how good it is, and its charges. `ask`: by its id; the text is what is wrong, or null. `curves`: shows the curves of a charge. */
@SuppressLint("SetTextI18n", "ViewConstructor")
class BatteryPage(context: Context, private val ask: (String) -> String?, private val curves: (Details, Details.Charge) -> Unit, leave: () -> Unit) : Page(context) {
    private val title = text(24f).apply { typeface = Typeface.DEFAULT_BOLD }
    private val name = text(16f)
    private val health = text(36f).apply { typeface = Typeface.DEFAULT_BOLD }
    private val result = text(16f)
    private val facts = TableLayout(context).apply { setColumnShrinkable(1, true) }
    private val heading = text(18f).apply { typeface = Typeface.DEFAULT_BOLD; text = "Charges" }
    private val note = text(14f)
    private val plain = title.currentTextColor
    private val life = LifeView(context, plain)
    private val charges = LinearLayout(context).apply { orientation = VERTICAL }
    private val scroll = ScrollView(context)

    /** Null: the page is closed. */
    var id: String? = null; private set
    private var details: Details? = null
    private val silent = Runnable { if (details == null) tell(SILENT) }

    init {
        val box = LinearLayout(context).apply { orientation = VERTICAL; setPadding(px(20), px(12), px(20), px(12)) }
        listOf(title, name, health, result).forEach { box.addView(it) }
        box.addView(facts, LayoutParams(-1, -2).apply { topMargin = px(8) })
        box.addView(life, LayoutParams(-1, px(190)).apply { topMargin = px(16) })
        box.addView(heading, LayoutParams(-1, -2).apply { topMargin = px(22) })
        box.addView(note, LayoutParams(-1, -2).apply { bottomMargin = px(4) })
        box.addView(charges, LayoutParams(-1, -2))
        addView(scroll.apply { addView(box) }, LayoutParams(-1, 0, 1f))
        addView(buttons(button("Back", leave)), LayoutParams(-1, -2))
    }

    /** First with what the list knows. */
    fun open(b: Battery) {
        id = b.id; details = null
        visibility = VISIBLE
        scroll.scrollTo(0, 0)
        title.text = "Battery ${b.no}"
        head(listOf(b.name, b.size).filter { it.isNotEmpty() }.joinToString(), b.health, b.color, if (b.holds.isEmpty()) "" else "holds ${b.holds}")
        table(listOf("Used in" to b.place, "Note" to b.note).filter { it.second.isNotEmpty() })
        life.show(emptyList(), 0)
        heading.visibility = GONE
        charges.removeAllViews()
        run(true)
    }

    fun close() { id = null; run(false); visibility = GONE }

    fun run(on: Boolean) {
        removeCallbacks(silent)
        val id = id ?: return
        if (!on) return
        val problem = ask(id)
        tell(problem ?: if (details == null) "Asking the computer ..." else null)
        if (problem == null) postDelayed(silent, PATIENCE)
    }

    private fun tell(text: String?) { note.text = text ?: "" ; note.visibility = if (text == null) GONE else VISIBLE }

    private fun head(what: String, percent: String, color: String, holds: String) {
        name.text = what
        health.text = percent.ifEmpty { "Not measured yet" }
        health.textSize = if (percent.length > 6 || percent.isEmpty()) 22f else 36f
        health.setTextColor(context.ink(color) ?: plain)
        result.text = holds
        result.visibility = if (holds.isEmpty()) GONE else VISIBLE
    }

    fun got(text: String) {
        if (id == null) return
        val d = Details.read(text)
        if (d == null) { if (details == null) { removeCallbacks(silent); tell("The computer doesn't know this battery any more.") }; return }
        // the answer for another one, from a moment ago
        if (d.id != id) return
        removeCallbacks(silent)
        details = d
        title.text = d.title
        head(d.name, d.health, d.color, d.result)
        table(d.facts)
        life.show(d.life, d.rated)
        heading.visibility = VISIBLE
        tell(when {
            d.charges.isEmpty() -> "No charges yet."
            else -> "Tap one to see its curves"
        })
        charges.removeAllViews()
        d.charges.forEach { charges.addView(row(d, it), LayoutParams(-1, -2).apply { topMargin = px(8) }) }
        if (d.more > 0) charges.addView(this.text(14f).apply { setText("${d.more} older ones are in the window on the computer"); alpha = .7f; setPadding(0, px(8), 0, px(8)) })
    }

    private fun table(all: List<Pair<String, String>>) {
        facts.removeAllViews()
        for ((name, value) in all) facts.addView(TableRow(context).apply {
            addView(this@BatteryPage.text(14f).apply { text = name; alpha = .65f; setPadding(0, px(2), px(16), px(2)) })
            addView(this@BatteryPage.text(14f).apply { text = value; setPadding(0, px(2), 0, px(2)) })
        })
    }

    /** A card with an arrow: there is more behind it. */
    private fun row(d: Details, c: Details.Charge) = LinearLayout(context).apply {
        gravity = Gravity.CENTER_VERTICAL
        background = surface(faded(plain, 22), plain, 12)
        setPadding(px(14), px(10), px(12), px(10))
        addView(words(c), LayoutParams(0, -2, 1f))
        addView(this@BatteryPage.text(26f).apply { text = "\u203A"; alpha = .7f; importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO }, LayoutParams(-2, -2).apply { marginStart = px(10) })
        setOnClickListener { curves(d, c) }
    }

    private fun words(c: Details.Charge) = this.text(14f).apply {
        val all = SpannableStringBuilder()
        fun add(part: String, color: Int?) {
            val from = all.length
            all.append(part)
            if (color != null) all.setSpan(ForegroundColorSpan(color), from, all.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
        }
        add("${c.time}  ", null); add(c.end, context.ink(c.color))
        add("\n${c.how}", null)
        if (c.numbers.isNotEmpty()) add("\n${c.numbers}", null)
        if (c.held.isNotEmpty()) add("\nholds ${c.held}", context.ink("green"))
        setText(all)
    }
}
