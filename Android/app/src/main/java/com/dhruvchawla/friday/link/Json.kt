// Friday for Android
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

package com.dhruvchawla.friday.link

class JsonException(message: String) : Exception(message)

/**
 * A small strict JSON reader. Android's own `org.json` is an empty stub in unit
 * tests, and a library would be more code than this. Objects become `Map`,
 * arrays `List`, whole numbers `Long`, other numbers `Double`.
 */
object Json {
    fun parse(text: String): Any? {
        val r = Reader(text)
        val value = r.value(0)
        r.space()
        if (r.at != text.length) r.fail("text after the end")
        return value
    }

    private const val MAX_DEPTH = 64
    private val NUMBER = Regex("-?(0|[1-9][0-9]*)(\\.[0-9]+)?([eE][+-]?[0-9]+)?")

    private class Reader(val text: String) {
        var at = 0

        fun fail(why: String): Nothing = throw JsonException("$why at $at")

        fun space() {
            while (at < text.length && text[at] in " \t\r\n") at++
        }

        fun next(): Char = if (at < text.length) text[at++] else fail("unexpected end")

        fun take(c: Char): Boolean {
            space()
            if (at < text.length && text[at] == c) {
                at++
                return true
            }
            return false
        }

        fun value(depth: Int): Any? {
            if (depth > MAX_DEPTH) fail("too deep")
            space()
            if (at >= text.length) fail("unexpected end")
            return when (text[at]) {
                '{' -> obj(depth)
                '[' -> array(depth)
                '"' -> string()
                't' -> word("true", true)
                'f' -> word("false", false)
                'n' -> word("null", null)
                else -> number()
            }
        }

        fun word(word: String, value: Any?): Any? {
            if (!text.startsWith(word, at)) fail("unknown word")
            at += word.length
            return value
        }

        fun number(): Any {
            val m = NUMBER.matchAt(text, at) ?: fail("unexpected character")
            at = m.range.last + 1
            return m.value.toLongOrNull() ?: m.value.toDouble()
        }

        fun obj(depth: Int): Map<String, Any?> {
            at++
            val out = LinkedHashMap<String, Any?>()
            if (take('}')) return out
            while (true) {
                space()
                if (at >= text.length || text[at] != '"') fail("a name is missing")
                val name = string()
                if (!take(':')) fail("':' is missing")
                // Two values for one name could show one thing and mean another.
                if (name in out) fail("the same name twice")
                out[name] = value(depth + 1)
                if (take('}')) return out
                if (!take(',')) fail("',' is missing")
            }
        }

        fun array(depth: Int): List<Any?> {
            at++
            val out = ArrayList<Any?>()
            if (take(']')) return out
            while (true) {
                out.add(value(depth + 1))
                if (take(']')) return out
                if (!take(',')) fail("',' is missing")
            }
        }

        fun string(): String {
            at++
            val out = StringBuilder()
            while (true) {
                val c = next()
                when {
                    c == '"' -> return out.toString()
                    c == '\\' -> out.append(escape())
                    c < ' ' -> fail("a control character in a string")
                    else -> out.append(c)
                }
            }
        }

        fun escape(): Char = when (val c = next()) {
            '"', '\\', '/' -> c
            'b' -> '\b'
            'f' -> '\u000C'
            'n' -> '\n'
            'r' -> '\r'
            't' -> '\t'
            'u' -> {
                val hex = String(CharArray(4) { next() })
                if (hex.any { it !in '0'..'9' && it !in 'a'..'f' && it !in 'A'..'F' }) fail("a bad \\u")
                hex.toInt(16).toChar()
            }
            else -> fail("a bad escape")
        }
    }
}
