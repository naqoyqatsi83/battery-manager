package app.batterymanager

import android.annotation.SuppressLint
import android.app.AlertDialog
import android.content.Context
import android.text.InputFilter
import android.text.InputType
import android.view.WindowManager
import android.widget.EditText
import android.widget.HorizontalScrollView
import android.widget.LinearLayout

/** What batteries are used in: the only thing of them that can be changed here. The computer checks and keeps it. */
object UsedIn {
    private const val LONGEST = 80

    /** For the computer: "place <id>,<id>,... <text>". */
    fun message(all: List<Battery>, place: String) = "place ${all.joinToString(",") { it.id }} ${place.trim().split(Regex("\\s+")).joinToString(" ").take(LONGEST)}".trimEnd()

    /** What was entered before, to choose from. The most used ones first. */
    fun known(all: List<Battery>) = all.map { it.place }.filter { it.isNotEmpty() }.groupingBy { it }.eachCount().entries.sortedWith(compareBy({ -it.value }, { it.key })).map { it.key }

    fun title(all: List<Battery>) = if (all.size == 1) "Battery ${all[0].no} is used in" else "${all.map { it.no }.sorted().joinToString()} are used in"

    /** Out of everything: it asks first, because nobody remembers afterwards where they were. */
    fun release(context: Context, some: List<Battery>, save: (String) -> Unit) {
        val places = some.map { it.place }.filter { it.isNotEmpty() }.distinct().joinToString()
        AlertDialog.Builder(context).setTitle("Release ${some.map { it.no }.sorted().joinToString()}?")
            .setMessage("They aren't used in anything then. Now in: $places")
            .setPositiveButton("Release") { _, _ -> save("") }.setNegativeButton("Cancel", null).show()
    }

    @SuppressLint("SetTextI18n")
    fun ask(context: Context, some: List<Battery>, everything: List<Battery>, save: (String) -> Unit) {
        val dp = context.resources.displayMetrics.density
        fun px(x: Int) = (x * dp).toInt()
        val field = EditText(context).apply {
            hint = "e.g. torch"; isSingleLine = true; textSize = 18f
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_CAP_SENTENCES
            filters = arrayOf(InputFilter.LengthFilter(LONGEST))
            // only if all of them are in the same
            setText(some.map { it.place }.distinct().singleOrNull() ?: "")
            setSelection(text.length)
        }
        val box = LinearLayout(context).apply { orientation = LinearLayout.VERTICAL; setPadding(px(20), px(8), px(20), 0); addView(field) }
        val known = known(everything)
        if (known.isNotEmpty()) box.addView(HorizontalScrollView(context).apply {
            isHorizontalScrollBarEnabled = false
            addView(LinearLayout(context).apply {
                for (k in known) addView(Push(context, k) { field.setText(k); field.setSelection(field.text.length) }, LinearLayout.LayoutParams(-2, -2).apply { marginEnd = px(8) })
            })
        }, LinearLayout.LayoutParams(-1, -2).apply { topMargin = px(8) })
        val dialog = AlertDialog.Builder(context).setTitle(title(some)).setView(box)
            .setPositiveButton("Save") { _, _ -> save(field.text.toString()) }
            .setNegativeButton("Cancel", null)
        if (some.any { it.place.isNotEmpty() }) dialog.setNeutralButton("In nothing") { _, _ -> save("") }
        dialog.show().window?.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_VISIBLE)
        field.requestFocus()
    }
}
