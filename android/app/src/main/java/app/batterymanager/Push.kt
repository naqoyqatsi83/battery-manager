package app.batterymanager

import android.annotation.SuppressLint
import android.content.Context
import android.content.res.ColorStateList
import android.content.res.Configuration
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.view.Gravity
import android.widget.Button
import android.widget.LinearLayout

/** All buttons of the app. MAIN: what somebody most likely wants here, at most one on a page. QUIET: only words, for what is hardly ever needed. OVER: on the camera's picture. */
@SuppressLint("ViewConstructor")
class Push(context: Context, name: String, kind: Kind = Kind.CALM, size: Float = 15f, action: () -> Unit) : Button(context) {
    enum class Kind { MAIN, CALM, QUIET, OVER }

    init {
        val dp = resources.displayMetrics.density
        val night = resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES
        val white = 0xFFFFFFFF.toInt()
        val black = 0xFF101418.toInt()
        val ink = when (kind) {
            // the blue for the night is a light one
            Kind.MAIN -> if (night) black else white
            Kind.CALM, Kind.QUIET -> if (night) white else black
            Kind.OVER -> white
        }
        val fill = when (kind) {
            Kind.MAIN -> context.getColor(R.color.blue)
            Kind.CALM -> (ink and 0xFFFFFF) or (30 shl 24)
            Kind.QUIET -> 0
            Kind.OVER -> 0xD0202428.toInt()
        }
        // the corners of the cards. Round are only the filters: something to switch on and off
        fun shape(color: Int) = GradientDrawable().apply { setColor(color); cornerRadius = 14 * dp }
        text = name
        textSize = size
        typeface = Typeface.DEFAULT_BOLD
        isAllCaps = false
        gravity = Gravity.CENTER
        setTextColor(ink)
        background = RippleDrawable(ColorStateList.valueOf((ink and 0xFFFFFF) or (60 shl 24)), shape(fill), shape(white))
        // flat, without the shadow of the usual ones
        stateListAnimator = null
        minWidth = 0
        minimumWidth = 0
        // enough for a finger
        minHeight = (48 * dp).toInt()
        minimumHeight = minHeight
        val side = ((if (size > 18f) 32 else 12) * dp).toInt()
        val high = ((if (size > 18f) 14 else 8) * dp).toInt()
        setPadding(side, high, side, high)
        setOnClickListener { action() }
    }

    override fun setEnabled(on: Boolean) {
        super.setEnabled(on)
        alpha = if (on) 1f else .4f
    }

    companion object {
        /** Next to each other: all equally wide, with a gap. One alone doesn't need the whole width. */
        fun row(context: Context, vararg all: Button) = LinearLayout(context).apply {
            val dp = resources.displayMetrics.density
            gravity = Gravity.CENTER
            for (b in all) {
                if (all.size == 1) b.minWidth = (160 * dp).toInt()
                addView(b, LinearLayout.LayoutParams(if (all.size == 1) -2 else 0, -2, if (all.size == 1) 0f else 1f).apply { marginStart = (4 * dp).toInt(); marginEnd = (4 * dp).toInt() })
            }
        }
    }
}
