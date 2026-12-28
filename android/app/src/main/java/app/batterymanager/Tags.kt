package app.batterymanager

import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.RectF

/** The marks at the highest and the lowest value, as in the window: a ring, and the value on its color. */
class Tags(private val dp: Float, scale: Float) {
    private val ink = Paint(Paint.ANTI_ALIAS_FLAG).apply { textSize = 12 * scale; textAlign = Paint.Align.CENTER; isFakeBoldText = true }
    private val fill = Paint(Paint.ANTI_ALIAS_FLAG)
    private val taken = ArrayList<RectF>()

    /** Before the first one of a picture. */
    fun begin() = taken.clear()

    /** Above the point (`up`) or below it, or wherever it hides no other one. */
    fun draw(canvas: Canvas, area: RectF, x: Float, y: Float, text: String, color: Int, up: Boolean) {
        // the colors are light on a dark background, and dark on a light one
        ink.color = if (Color.luminance(color) > .25f) DARK else Color.WHITE
        val wide = ink.measureText(text) + 10 * dp
        val high = ink.descent() - ink.ascent() + 2 * dp
        val side = wide / 2 + 8 * dp
        val above = (high / 2 + 7 * dp) * if (up) -1 else 1
        val places = listOf(0f to above, -side to 0f, side to 0f, 0f to -above).map { (dx, dy) ->
            RectF(x + dx - wide / 2, y + dy - high / 2, x + dx + wide / 2, y + dy + high / 2)
                .apply { offset((area.left - left).coerceAtLeast(0f) - (right - area.right).coerceAtLeast(0f), 0f) }
        }
        val r = places.firstOrNull { p -> area.contains(p) && !p.contains(x, y) && taken.none { RectF.intersects(it, p) } } ?: places[0]
        taken += r
        fill.color = color
        canvas.drawCircle(x, y, 5 * dp, fill)
        canvas.drawRoundRect(r, 3 * dp, 3 * dp, fill)
        fill.color = ink.color
        canvas.drawCircle(x, y, 2.5f * dp, fill)
        canvas.drawText(text, r.centerX(), r.centerY() - (ink.ascent() + ink.descent()) / 2, ink)
    }

    private companion object { const val DARK = 0xFF0E0F12.toInt() }
}
