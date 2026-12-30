package app.batterymanager

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.text.format.DateUtils
import android.view.Gravity
import android.widget.CheckBox
import android.widget.LinearLayout
import android.widget.ScrollView

/** What can be chosen. `follow`: the app shall tell something while it is closed, or not any more. `remove`: one of the computers. */
@SuppressLint("SetTextI18n", "ViewConstructor")
class SettingsPage(context: Context, private val link: Link, private val follow: (Boolean) -> Unit, private val remove: (Computers.One) -> Unit, pair: () -> Unit, leave: () -> Unit) : Page(context) {
    private val box = LinearLayout(context).apply { orientation = VERTICAL; setPadding(px(16), px(12), px(16), px(12)) }
    private val scroll = ScrollView(context)
    private val tell = choice("Tell me what happens in the charger") { link.background = it; follow(it) }
    private val each = choice("About every finished battery") { link.each = it }
    private val steps = choice("About every step of a program, too") { link.steps = it }
    private val full = choice("When one should be full but is still charging") { link.full = it }
    private val sound = choice("With sound when finished") { link.sound = it }
    private val remind = choice("Once a month, when some should be measured again") { link.remind = it }
    private val paired = LinearLayout(context).apply { orientation = VERTICAL }
    /** What is shown of them now: only made again when that changes. */
    private var made: Any? = null
    val shown get() = visibility == VISIBLE

    init {
        box.addView(text(24f).apply { text = "Settings"; typeface = Typeface.DEFAULT_BOLD; setPadding(px(4), 0, px(4), 0) })
        card("Messages").apply { listOf(tell, each, steps, full, sound, remind).forEach { addView(it, LayoutParams(-1, -2)) } }
        card("Computers").apply {
            addView(paired, LayoutParams(-1, -2))
            addView(button("Pair with another", pair), LayoutParams(-1, -2).apply { topMargin = px(10) })
        }
        addView(scroll.apply { addView(box) }, LayoutParams(-1, 0, 1f))
        addView(buttons(button("Back", leave)), LayoutParams(-1, -2))
    }

    private fun choice(name: String, action: (Boolean) -> Unit): CheckBox {
        val box = CheckBox(context)
        box.text = name
        box.textSize = 16f
        box.minimumHeight = px(48)
        box.setOnClickListener { action(box.isChecked); show() }
        return box
    }

    private fun card(title: String) = LinearLayout(context).apply {
        orientation = VERTICAL
        background = GradientDrawable().apply { setColor(faded(text(16f).currentTextColor, 16)); cornerRadius = 14 * dp }
        setPadding(px(14), px(12), px(14), px(12))
        addView(text(16f).apply { text = title; typeface = Typeface.DEFAULT_BOLD })
    }.also { box.addView(it, LayoutParams(-1, -2).apply { topMargin = px(10) }) }

    private fun row(one: Computers.One) = LinearLayout(context).apply {
        gravity = Gravity.CENTER_VERTICAL
        val words = LinearLayout(context)
        words.orientation = VERTICAL
        words.addView(this@SettingsPage.text(16f).apply { text = name(one) })
        words.addView(this@SettingsPage.text(14f).apply {
            text = state(one)
            if (link.connected(one.id)) setTextColor(context.getColor(R.color.good)) else alpha = .7f
        })
        addView(words, LayoutParams(0, -2, 1f))
        addView(Push(context, "Remove", Push.Kind.QUIET) { remove(one) }.apply { typeface = Typeface.DEFAULT; alpha = .7f; contentDescription = "Remove ${name(one)}" }, LayoutParams(-2, -2).apply { marginStart = px(10) })
    }

    fun open() { visibility = VISIBLE; scroll.scrollTo(0, 0); show() }
    fun close() { visibility = GONE }

    fun show() {
        if (!shown) return
        tell.isChecked = link.background
        // without the first one there are no messages at all
        listOf(steps, full, sound, remind).forEach { it.isEnabled = link.background }
        // finished is the last step
        each.isEnabled = link.background && !link.steps
        each.isChecked = link.each || link.steps
        steps.isChecked = link.steps
        full.isChecked = link.full
        sound.isChecked = link.sound
        remind.isChecked = link.remind
        val all = link.computers.all()
        val now = all.map { Triple(it.id, name(it), state(it)) }
        if (now == made) return
        made = now
        paired.removeAllViews()
        all.forEach { paired.addView(row(it), LayoutParams(-1, -2).apply { topMargin = px(8) }) }
    }

    private fun state(one: Computers.One) = when {
        link.connected(one.id) -> "connected now"
        one.seen == 0L -> "not connected yet"
        else -> "last connected ${DateUtils.getRelativeTimeSpanString(one.seen * 1000, System.currentTimeMillis(), DateUtils.MINUTE_IN_MILLIS)}"
    }

    companion object {
        fun name(one: Computers.One) = one.name.ifEmpty { "New computer" }
    }
}
