// Friday for Android
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

package com.dhruvchawla.friday.link

/**
 * Makes hidden characters visible. An approval must read as what will really
 * run, and text-direction or zero-width characters can make a command look
 * like another one. Line breaks stay; everything else unseen becomes `<U+202E>`.
 */
fun visible(text: String): String = buildString {
    var i = 0
    while (i < text.length) {
        val c = text.codePointAt(i)
        i += Character.charCount(c)
        if (c != '\n'.code && isHidden(c)) append("<U+%04X>".format(java.util.Locale.ROOT, c)) else appendCodePoint(c)
    }
}

private fun isHidden(c: Int): Boolean = when (Character.getType(c).toByte()) {
    Character.CONTROL,
    Character.FORMAT,
    Character.SURROGATE,
    Character.PRIVATE_USE,
    Character.UNASSIGNED,
    Character.LINE_SEPARATOR,
    Character.PARAGRAPH_SEPARATOR,
    -> true
    Character.SPACE_SEPARATOR -> c != ' '.code
    // Letters and marks that draw nothing: Hangul fillers, variation selectors.
    else -> c in 0x115F..0x1160 || c == 0x3164 || c == 0xFFA0 || c == 0x034F ||
        c in 0xFE00..0xFE0F || c in 0xE0100..0xE01EF || c == 0x2800
}
