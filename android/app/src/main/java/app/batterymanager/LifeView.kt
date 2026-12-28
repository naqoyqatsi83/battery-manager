package app.batterymanager

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.DashPathEffect
import android.graphics.Paint
import android.graphics.RectF
import android.text.format.DateUtils
import android.view.MotionEvent
import android.view.View
import kotlin.math.abs

/** What a battery held over its life, with the line of what its label says. A finger on it reads the values. */
@SuppressLint("ViewConstructor")
class LifeView(context: Context, plain: Int) : View(context) {
    private val dp = resources.displayMetrics.density
    private val scale = resources.displayMetrics.scaledDensity
    private val green = context.getColor(R.color.good)
    private val stroke = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = green; strokeWidth = 2 * dp }
    private val grid = Paint().apply { color = plain; alpha = 50; strokeWidth = dp }
    private val label = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = plain; alpha = 130; strokeWidth = dp; style = Paint.Style.STROKE; pathEffect = DashPathEffect(floatArrayOf(5 * dp, 4 * dp), 0f) }
    private val small = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = plain; alpha = 180; textSize = 12 * scale }
    private val head = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = plain; textSize = 15 * scale; isFakeBoldText = true }
    private val mark = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = green; textSize = 12 * scale; isFakeBoldText = true }
    private val tags = Tags(dp, scale)
    private val area = RectF()
    private var all = emptyList<Details.Measured>()
    private var rated = 0
    private var touched: Int? = null

    private val x0 get() = 50 * dp
    private val x1 get() = width - 16 * dp
    private val y0 get() = 30 * dp
    private val y1 get() = height - 22 * dp

    /** The oldest first. One alone is no curve. */
    fun show(measured: List<Details.Measured>, onLabel: Int) {
        all = measured; rated = onLabel; touched = null
        visibility = if (measured.size > 1) VISIBLE else GONE
        invalidate()
    }

    private fun px(m: Details.Measured): Float {
        val longest = all.first().ago; val span = (longest - all.last().ago).coerceAtLeast(1L)
        return x0 + (longest - m.ago).toFloat() / span * (x1 - x0)
    }

    private fun day(m: Details.Measured) = DateUtils.formatDateTime(context, System.currentTimeMillis() - m.ago * 1000, DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_ABBREV_MONTH)

    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(e: MotionEvent): Boolean {
        touched = if (e.actionMasked == MotionEvent.ACTION_CANCEL) null else all.indices.minByOrNull { abs(px(all[it]) - e.x) }
        invalidate()
        return true
    }

    override fun onDraw(canvas: Canvas) {
        if (all.size < 2) return
        val top = maxOf(all.maxOf { it.mah }, rated) * 1.15f
        fun py(mah: Int) = y1 - mah / top * (y1 - y0)
        val one = touched?.let(all::getOrNull)
        canvas.drawText("Capacity, mAh", 0f, 15 * dp, head)
        if (one != null) canvas.drawText("${one.mah}, ${if (rated > 0) "${one.mah * 100 / rated} %, " else ""}${day(one)}", head.measureText("Capacity, mAh") + 10 * dp, 15 * dp, mark)
        small.textAlign = Paint.Align.RIGHT
        for (value in Curve.values(0f, top).first) {
            canvas.drawLine(x0, py(value.toInt()), x1, py(value.toInt()), grid)
            canvas.drawText("%.0f".format(value), x0 - 6 * dp, py(value.toInt()) + 4 * dp, small)
        }
        if (rated > 0) {
            canvas.drawLine(x0, py(rated), x1, py(rated), label)
            canvas.drawText("on the label", x1, py(rated) - 4 * dp, small)
        }
        all.zipWithNext { a, b -> canvas.drawLine(px(a), py(a.mah), px(b), py(b.mah), stroke) }
        for (m in all) canvas.drawCircle(px(m), py(m.mah), (if (m === one) 6 else 4) * dp, stroke)
        area.set(x0 - 16 * dp, y0, x1 + 16 * dp, y1)
        tags.begin()
        val highest = all.maxBy { it.mah }
        val lowest = all.minBy { it.mah }
        tags.draw(canvas, area, px(highest), py(highest.mah), "${highest.mah}", green, true)
        if (lowest.mah != highest.mah) tags.draw(canvas, area, px(lowest), py(lowest.mah), "${lowest.mah}", green, false)
        small.textAlign = Paint.Align.LEFT
        canvas.drawText(day(all.first()), x0, height - 5 * dp, small)
        small.textAlign = Paint.Align.RIGHT
        canvas.drawText(day(all.last()), x1, height - 5 * dp, small)
    }
}
