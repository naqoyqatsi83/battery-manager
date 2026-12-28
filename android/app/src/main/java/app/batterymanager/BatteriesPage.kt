package app.batterymanager

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Typeface
import android.text.Editable
import android.text.InputType
import android.text.TextWatcher
import android.text.format.DateUtils
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.inputmethod.InputMethodManager
import android.widget.BaseAdapter
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ListView
import android.widget.TextView

/** All batteries, to look for one. `ask`: for a new list; the text is what is wrong, or null. */
@SuppressLint("SetTextI18n", "ViewConstructor")
class BatteriesPage(context: Context, private val batteries: Batteries, private val ask: () -> String?, private val choose: (Battery) -> Unit, scan: () -> Unit, leave: () -> Unit) : Page(context) {
    private val find = EditText(context).apply { hint = "Find: number, vendor, torch ..."; textSize = 16f; isSingleLine = true; inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS }
    private val state = text(14f)
    private val plain = state.currentTextColor
    private val list = ListView(context)
    private var seen = emptyList<Battery>()
    private var connected = false
    val shown get() = visibility == VISIBLE

    private val rows = object : BaseAdapter() {
        override fun getCount() = seen.size
        override fun getItem(i: Int) = seen[i]
        override fun getItemId(i: Int) = i.toLong()
        override fun getView(i: Int, old: View?, parent: ViewGroup): View = (old as? Row ?: Row()).also { it.show(seen[i]) }
    }

    init {
        // the keyboard comes only when somebody touches the field
        isFocusableInTouchMode = true
        addView(LinearLayout(context).apply {
            setPadding(px(16), px(8), px(16), 0)
            addView(find, LayoutParams(0, -2, 1f))
        })
        addView(state.apply { setPadding(px(20), px(4), px(16), px(6)); alpha = .8f })
        addView(list.apply { adapter = rows; setOnItemClickListener { _, _, i, _ -> hideKeys(); seen.getOrNull(i)?.let(choose) } }, LayoutParams(-1, 0, 1f))
        addView(buttons(button("Back", leave), button("Scan a sticker") { hideKeys(); scan() }), LayoutParams(-1, -2))
        find.addTextChangedListener(object : TextWatcher {
            override fun beforeTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}
            override fun onTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}
            override fun afterTextChanged(s: Editable?) = show()
        })
    }

    private var problem: String? = null
    private val again = object : Runnable { override fun run() { problem = ask(); show(); postDelayed(this, EVERY) } }

    fun open() { visibility = VISIBLE; find.setText(""); list.setSelection(0); requestFocus(); run(true) }
    fun close() { hideKeys(); run(false); visibility = GONE }

    /** Only asks while somebody sees it. */
    fun run(on: Boolean) {
        removeCallbacks(again)
        if (on && shown) again.run()
    }

    fun find(text: String) { find.setText(text) }
    fun connected(on: Boolean) {
        if (on == connected) return
        connected = on
        run(true)
    }

    private fun hideKeys() { context.getSystemService(InputMethodManager::class.java).hideSoftInputFromWindow(windowToken, 0); requestFocus() }

    /** There is news, or somebody looks for something. */
    fun show() {
        if (!shown) return
        val all = batteries.all
        seen = all.filter { it.hit(find.text.toString()) }
        val time = if (batteries.time == 0L) "" else DateUtils.formatDateTime(context, batteries.time, DateUtils.FORMAT_SHOW_TIME or if (DateUtils.isToday(batteries.time)) 0 else DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_ABBREV_MONTH)
        val count = if (seen.size == all.size) "${all.size} batteries" else "${seen.size} of ${all.size} batteries"
        state.text = when {
            problem != null -> listOf(problem, if (time.isEmpty()) "" else "$count, as they were at $time").filter { !it.isNullOrEmpty() }.joinToString("\n")
            time.isEmpty() -> "Asking the computer ..."
            else -> count
        }
        state.setTextColor(if (problem == null) plain else context.ink("orange") ?: plain)
        rows.notifyDataSetChanged()
    }

    private inner class Row : LinearLayout(context) {
        private fun part(size: Float, faded: Boolean) = TextView(context).apply { textSize = size; if (faded) alpha = .7f }
        private val number = part(18f, false).apply { typeface = Typeface.DEFAULT_BOLD }
        private val name = part(14f, false)
        private val more = part(14f, true).apply { maxLines = 2 }
        private val health = part(16f, false).apply { typeface = Typeface.DEFAULT_BOLD; gravity = Gravity.END }
        private val holds = part(13f, true).apply { gravity = Gravity.END }
        private val inside = part(14f, false)

        init {
            gravity = Gravity.CENTER_VERTICAL
            setPadding(px(20), px(8), px(20), px(8))
            addView(LinearLayout(context).apply { orientation = VERTICAL; listOf(number, name, inside, more).forEach { addView(it) } }, LayoutParams(0, -2, 1f))
            addView(LinearLayout(context).apply { orientation = VERTICAL; addView(health, LayoutParams(-1, -2)); addView(holds, LayoutParams(-1, -2)) }, LayoutParams(-2, -2).apply { marginStart = px(12) })
        }

        private fun put(t: TextView, text: String) { t.text = text; t.visibility = if (text.isEmpty()) GONE else VISIBLE }

        fun show(b: Battery) {
            alpha = if (b.retired) .6f else 1f
            number.text = b.no.toString()
            put(name, listOf(b.name, b.size).filter { it.isNotEmpty() }.joinToString())
            // what was in the charger then isn't news any more
            put(inside, if (problem == null) b.inside else "")
            inside.setTextColor(context.ink(b.ink) ?: plain)
            put(more, listOf(if (b.retired) "retired" else b.place, b.note).filter { it.isNotEmpty() }.joinToString())
            health.text = b.health.ifEmpty { "–" }
            health.setTextColor(context.ink(b.color) ?: plain)
            put(holds, if (b.health.isEmpty()) "not measured" else b.holds)
        }
    }

    private companion object { const val EVERY = 30_000L }
}
