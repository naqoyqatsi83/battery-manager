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
import android.widget.HorizontalScrollView
import android.widget.LinearLayout
import android.widget.ListView
import android.widget.PopupMenu
import android.widget.TextView

/** All batteries, to look for one. `ask`: for a new list; the text is what is wrong, or null. */
@SuppressLint("SetTextI18n", "ViewConstructor")
class BatteriesPage(context: Context, private val batteries: Batteries, private val ask: () -> String?, private val choose: (Battery) -> Unit, set: () -> Unit, scan: () -> Unit, leave: () -> Unit) : Page(context) {
    private val find = EditText(context).apply { hint = "Find: number, vendor, torch ..."; textSize = 16f; isSingleLine = true; inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS }
    private val state = text(14f)
    private val plain = state.currentTextColor
    private val list = ListView(context)
    private var seen = emptyList<Battery>()
    private var connected = false
    private var filter = Filter()
    private val chips = LinearLayout(context).apply { setPadding(px(14), 0, px(14), 0) }
    /** What the chips show now: they are only made again when that changes. */
    private var made: Any? = null
    private val every = text(14f).apply { text = "Show all"; typeface = Typeface.DEFAULT_BOLD; setTextColor(context.getColor(R.color.blue)); setPadding(px(16), px(10), px(20), px(10)); setOnClickListener { pick(Filter()) } }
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
        addView(HorizontalScrollView(context).apply { isHorizontalScrollBarEnabled = false; addView(chips) }, LayoutParams(-1, -2).apply { topMargin = px(6) })
        addView(LinearLayout(context).apply {
            gravity = Gravity.CENTER_VERTICAL
            minimumHeight = px(40)
            addView(state.apply { setPadding(px(20), px(4), px(16), px(6)); alpha = .8f }, LayoutParams(0, -2, 1f))
            addView(every)
        })
        addView(list.apply { adapter = rows; setOnItemClickListener { _, _, i, _ -> hideKeys(); seen.getOrNull(i)?.let(choose) } }, LayoutParams(-1, 0, 1f))
        addView(buttons(button("Back", leave), button("Find a set") { hideKeys(); set() }, first("Scan a sticker") { hideKeys(); scan() }), LayoutParams(-1, -2))
        find.addTextChangedListener(object : TextWatcher {
            override fun beforeTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}
            override fun onTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}
            override fun afterTextChanged(s: Editable?) = show()
        })
    }

    private var problem: String? = null
    private val again = object : Runnable { override fun run() { problem = ask(); show(); postDelayed(this, EVERY) } }

    fun open(with: Filter = Filter()) { visibility = VISIBLE; find(""); filter = with; list.setSelection(0); requestFocus(); run(true) }
    fun close() { hideKeys(); run(false); visibility = GONE }

    /** Only asks while somebody sees it. */
    fun run(on: Boolean) {
        removeCallbacks(again)
        if (on && shown) again.run()
    }

    fun find(text: String) { filter = Filter(); find.setText(text) }

    private fun pick(f: Filter) { filter = f; list.setSelection(0); show() }

    private fun chip(name: String, on: Boolean, action: (View) -> Unit) =
        chips.addView(chip(name, on, plain, action), LayoutParams(-2, -2).apply { marginStart = px(4); marginEnd = px(4) })

    /** One of many: a menu. Not if there is nothing to choose. */
    private fun menu(every: String, values: List<String>, chosen: String?, pick: (String?) -> Unit) {
        if (values.size < 2 && chosen == null) return
        chip("${chosen ?: every}  \u25BE", chosen != null) { v ->
            PopupMenu(context, v).apply {
                (listOf(every) + values).forEachIndexed { i, name -> menu.add(0, i, i, name) }
                setOnMenuItemClickListener { pick(if (it.itemId == 0) null else values[it.itemId - 1]); true }
            }.show()
        }
    }

    private fun filters(c: Choices) {
        filter = filter.among(c)
        val now = listOf(filter, c.sizes, c.inside, c.vendors, c.techs, c.places, c.healths, c.retired, c.measure)
        if (now == made) return
        made = now
        chips.removeAllViews()
        // only from the page Fleet: here the search does the same
        filter.kind?.let { chip(it, true) { pick(filter.copy(kind = null)) } }
        if (filter.others.isNotEmpty()) chip("Other vendors", true) { pick(filter.copy(others = emptySet())) }
        if (c.sizes.size > 1) c.sizes.forEach { s -> chip(s, s in filter.sizes) { pick(filter.size(s)) } }
        if (c.inside) chip("In a charger", filter.inside) { pick(filter.copy(inside = !filter.inside)) }
        if (c.retired) chip("Without retired", filter.active) { pick(filter.copy(active = !filter.active)) }
        if (c.measure) chip("To measure", filter.measure) { pick(filter.copy(measure = !filter.measure, soon = false)) }
        menu("Any health", c.healths.map { it.word }, filter.health?.word) { word -> pick(filter.copy(health = Health.entries.find { it.word == word })) }
        menu("All vendors", c.vendors, filter.vendor) { pick(filter.copy(vendor = it, others = emptySet())) }
        menu("All types", c.techs, filter.tech) { pick(filter.copy(tech = it)) }
        menu("Used anywhere", c.places, filter.place) { pick(filter.copy(place = it)) }
    }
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
        filters(Choices(all, problem == null))
        every.visibility = if (filter.on) VISIBLE else GONE
        seen = all.filter { filter.fits(it) && it.hit(find.text.toString()) }
        // those that wait for the longest time first, and those that were never measured after them
        if (filter.measure) seen = seen.sortedBy { it.left() ?: Int.MAX_VALUE }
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
        private val next = part(13f, false).apply { gravity = Gravity.END }
        private val inside = part(14f, false)

        init {
            gravity = Gravity.CENTER_VERTICAL
            setPadding(px(20), px(8), px(20), px(8))
            addView(LinearLayout(context).apply { orientation = VERTICAL; listOf(number, name, inside, more).forEach { addView(it) } }, LayoutParams(0, -2, 1f))
            addView(LinearLayout(context).apply { orientation = VERTICAL; addView(health, LayoutParams(-1, -2)); addView(holds, LayoutParams(-1, -2)); addView(next, LayoutParams(-1, -2)) }, LayoutParams(-2, -2).apply { marginStart = px(12) })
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
            val left = b.left()
            put(next, if (left == null) "" else if (left > 0) "CYCLE in $left ${if (left == 1) "day" else "days"}" else "CYCLE is due")
            next.alpha = if (left != null && left <= 0) 1f else .7f
            next.setTextColor((if (left != null && left <= 0) context.ink("orange") else null) ?: plain)
        }
    }

    private companion object { const val EVERY = 30_000L }
}
