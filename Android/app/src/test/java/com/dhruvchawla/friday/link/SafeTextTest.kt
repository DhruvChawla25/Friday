// Friday for Android
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

package com.dhruvchawla.friday.link

import javax.crypto.KeyGenerator
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Test

class SafeTextTest {
    @Test
    fun ordinaryTextStays() {
        for (text in listOf("", "rm -rf ../other", "a\nb", "café 日本 हिन्दी 😀")) assertEquals(text, visible(text))
    }

    @Test
    fun hiddenCharactersShow() {
        assertEquals("rm <U+202E>x", visible("rm \u202Ex"))
        assertEquals("a<U+200B>b<U+2066>", visible("a\u200Bb\u2066"))
        assertEquals("a<U+000D>b<U+0009><U+001B>[2K", visible("a\rb\t\u001B[2K"))
        assertEquals("a<U+00A0>b<U+2028><U+3164>", visible("a\u00A0b\u2028\u3164"))
        assertEquals("<U+E0041><U+D83D>", visible("\uDB40\uDC41\uD83D"))
    }

    @Test
    fun sealedTextOpensOnlyWithItsKey() {
        val keys = KeyGenerator.getInstance("AES").apply { init(256) }
        val key = keys.generateKey()
        val sealed = SealedText.seal(key, "token")
        assertEquals("token", SealedText.open(key, sealed))
        assertNotEquals("a new IV every time", sealed, SealedText.seal(key, "token"))
        assertNull(SealedText.open(keys.generateKey(), sealed))
        val changed = (if (sealed[20] == 'A') "B" else "A").let { sealed.replaceRange(20, 21, it) }
        for (bad in listOf(changed, "", "AAAA", "not base64!")) assertNull(bad, SealedText.open(key, bad))
    }
}
