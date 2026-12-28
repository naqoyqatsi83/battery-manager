package app.batterymanager

import android.annotation.SuppressLint
import android.content.Context
import android.view.Gravity
import android.widget.Button
import android.widget.LinearLayout
import android.widget.TextView

/** The color with this name, for a light or a dark background. Null: the usual one of the text. */
fun Context.ink(name: String): Int? = when (name) {
    "green" -> R.color.good
    "orange" -> R.color.orange
    "red" -> R.color.red
    "blue" -> R.color.blue
    else -> null
}?.let(::getColor)

/** Something that lies over the whole screen, with its buttons at the bottom. */
@SuppressLint("ViewConstructor")
abstract class Page(context: Context) : LinearLayout(context) {
    protected val dp = resources.displayMetrics.density
    protected fun px(x: Int) = (x * dp).toInt()
    protected fun text(size: Float) = TextView(context).apply { textSize = size }
    protected fun button(name: String, action: () -> Unit) = Button(context).apply { isAllCaps = false; text = name; setOnClickListener { action() } }
    protected fun buttons(vararg all: Button) = LinearLayout(context).apply { gravity = Gravity.CENTER; all.forEach { addView(it) } }

    protected fun touchable(v: android.view.View) {
        val touch = context.obtainStyledAttributes(intArrayOf(android.R.attr.selectableItemBackground))
        v.background = touch.getDrawable(0)
        touch.recycle()
    }

    init {
        orientation = VERTICAL
        isClickable = true          // nothing goes through to what is behind it
        // the same as behind the rest of the app: some phones have another colorBackground
        val window = context.obtainStyledAttributes(intArrayOf(android.R.attr.windowBackground))
        background = window.getDrawable(0)
        window.recycle()
        visibility = GONE
    }

    companion object {
        const val OLDER = "The program on the computer is older than this app and doesn't know this question yet. Update it there."
        const val AWAY = "The computer isn't connected."
        const val SILENT = "The computer doesn't answer."
        const val PATIENCE = 8_000L
    }
}
