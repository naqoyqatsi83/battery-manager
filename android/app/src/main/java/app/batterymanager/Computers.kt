package app.batterymanager

import java.security.MessageDigest
import java.util.Base64

/** The paired computers, a line for each: "<key> <unix time when it was last here, or 0> <name>". */
class Computers(private val load: () -> String, private val save: (String) -> Unit) {
    class One(val key: ByteArray, val seen: Long, val name: String) {
        /** Stands for the key where the key itself has no business. */
        val id = MessageDigest.getInstance("SHA-256").digest(key).take(8).joinToString("") { "%02x".format(it) }
        fun line() = "${Base64.getEncoder().encodeToString(key)} $seen $name"
    }

    @Synchronized fun all(): List<One> = load().lines().mapNotNull {
        val w = it.split(' ', limit = 3)
        val key = try { Base64.getDecoder().decode(w[0]) } catch (_: IllegalArgumentException) { return@mapNotNull null }
        if (key.size != 32) null else One(key, w.getOrNull(1)?.toLongOrNull() ?: 0, w.getOrNull(2) ?: "")
    }

    private fun put(all: List<One>) = save(all.joinToString("\n") { it.line() })

    /** The newest is the last one. */
    @Synchronized fun add(key: ByteArray) { if (all().none { it.key.contentEquals(key) }) put(all() + One(key, 0, "")) }
    @Synchronized fun remove(id: String) = put(all().filter { it.id != id })
    @Synchronized fun met(id: String, name: String, now: Long) = put(all().map { if (it.id == id) One(it.key, now, name) else it })
    /** The connection has ended: it was here until now. */
    @Synchronized fun left(id: String, now: Long) = put(all().map { if (it.id == id) One(it.key, now, it.name) else it })
}

/** Finished batteries, or steps, that were told already: the computer repeats itself after every reconnect. */
class Told(private val load: () -> String, private val save: (String) -> Unit) {
    /** From lines "<id> <text>" those that are news, as id and text. */
    @Synchronized fun news(lines: List<String>): List<Pair<String, String>> {
        val old = load().split(' ').filter { it.isNotEmpty() }
        val new = lines.filter { ' ' in it && it.substringBefore(' ') !in old }
        if (new.isNotEmpty()) save((old + new.map { it.substringBefore(' ') }).takeLast(100).joinToString(" "))
        return new.map { it.substringBefore(' ') to it.substringAfter(' ') }
    }
}
