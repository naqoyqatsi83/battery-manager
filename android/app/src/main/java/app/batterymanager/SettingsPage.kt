package app.batterymanager

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.widget.CheckBox
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView

/** What can be chosen. `follow`: the app shall tell something while it is closed, or not any more. `computers`: shows the paired ones. */
@SuppressLint("SetTextI18n", "ViewConstructor")
class SettingsPage(context: Context, private val link: Link, private val follow: (Boolean) -> Unit, computers: () -> Unit, pair: () -> Unit, leave: () -> Unit) : Page(context) {
    private val box = LinearLayout(context).apply { orientation = VERTICAL; setPadding(px(16), px(12), px(16), px(12)) }
    private val scroll = ScrollView(context)
    private val tell = choice("Tell me what happens in the charger") { link.background = it; follow(it) }
    private val each = choice("About every finished battery") { link.each = it }
    private val steps = choice("About every step of a program, too") { link.steps = it }
    private val full = choice("When one should be full but is still charging") { link.full = it }
    private val sound = choice("With sound when finished") { link.sound = it }
    private val paired: TextView = text(16f).apply { setPadding(0, px(6), 0, px(6)) }
    val shown get() = visibility == VISIBLE

    init {
        box.addView(text(24f).apply { text = "Settings"; typeface = Typeface.DEFAULT_BOLD; setPadding(px(4), 0, px(4), 0) })
        card("Messages").apply { listOf(tell, each, steps, full, sound).forEach { addView(it, LayoutParams(-1, -2)) } }
        card("Computers").apply {
            addView(paired)
            addView(LinearLayout(context).apply {
                addView(button("Show them", computers))
                addView(button("Pair with another", pair))
            })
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

    fun open() { visibility = VISIBLE; scroll.scrollTo(0, 0); show() }
    fun close() { visibility = GONE }

    fun show() {
        if (!shown) return
        tell.isChecked = link.background
        // without the first one there are no messages at all
        listOf(steps, full, sound).forEach { it.isEnabled = link.background }
        // finished is the last step
        each.isEnabled = link.background && !link.steps
        each.isChecked = link.each || link.steps
        steps.isChecked = link.steps
        full.isChecked = link.full
        sound.isChecked = link.sound
        paired.text = link.computers.all().joinToString("\n") { it.name.ifEmpty { "New computer" } }
    }
}
