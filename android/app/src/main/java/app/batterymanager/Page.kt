package app.batterymanager

import android.annotation.SuppressLint
import android.content.Context
import android.content.res.ColorStateList
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.view.View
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
    protected fun button(name: String, action: () -> Unit) = Pill(context, name, action = action)
    /** The one that somebody most likely wants here. */
    protected fun first(name: String, action: () -> Unit) = Pill(context, name, Pill.Kind.MAIN, action = action)
    protected fun buttons(vararg all: Button) = Pill.row(context, *all).apply { setPadding(px(12), px(8), px(12), px(8)) }

    /** Something to tap has to look like it: a surface of its own that answers to the finger. */
    protected fun surface(color: Int, ink: Int, round: Int, line: Int = 0): RippleDrawable {
        fun shape(fill: Int) = GradientDrawable().apply { setColor(fill); cornerRadius = round * dp; if (line != 0) setStroke(px(1), line) }
        return RippleDrawable(ColorStateList.valueOf(faded(ink, 60)), shape(color), shape(ink))
    }
    /** Something to choose, that can be seen as that also while it is off. */
    protected fun chip(name: String, on: Boolean, ink: Int, action: (View) -> Unit): TextView {
        val blue = context.getColor(R.color.blue)
        val c = text(14f)
        c.text = name
        c.setPadding(px(14), px(9), px(14), px(9))
        c.setTextColor(if (on) blue else ink)
        if (on) c.typeface = Typeface.DEFAULT_BOLD
        c.background = surface(if (on) faded(blue, 45) else 0, ink, 18, if (on) blue else faded(ink, 90))
        c.isSelected = on
        c.setOnClickListener(action)
        return c
    }
    protected fun faded(color: Int, alpha: Int) = (color and 0xFFFFFF) or (alpha shl 24)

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
