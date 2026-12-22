// Friday for Android
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

package com.dhruvchawla.friday.link

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ServerAddressTest {
    @Test
    fun theWholeTailscaleRangeAndNothingElse() {
        for (ip in listOf("100.64.0.0", "100.64.0.1", "100.101.102.103", "100.127.255.255")) {
            assertEquals("$ip:7341", ServerAddress.parse(ip).toString())
        }
        for (ip in listOf(
            "100.63.255.255", "100.128.0.0", "99.64.0.1", "101.64.0.1", "100.0.0.1",
            "127.0.0.1", "192.168.1.5", "10.0.0.1", "0.0.0.0", "8.8.8.8",
        )) {
            assertNull(ip, ServerAddress.parse(ip))
        }
    }

    @Test
    fun formsAndPorts() {
        assertEquals("100.64.0.1:80", ServerAddress.parse(" http://100.64.0.1:80/ ").toString())
        assertEquals("http://100.64.0.1:7341/tasks", ServerAddress.parse("100.64.0.1")!!.url("/tasks").toString())
        assertEquals(65535, ServerAddress.parse("100.64.0.1:65535")?.port)
        for (port in listOf("0", "65536", "-1", "+1", "", "080", "99999999999", "7341x")) {
            assertNull(port, ServerAddress.parse("100.64.0.1:$port"))
        }
    }

    @Test
    fun nothingThatOnlyLooksLikeAnAddress() {
        for (text in listOf(
            "", "arch-laptop", "localhost", "https://100.64.0.1", "http://http://100.64.0.1",
            "100.64.0.1@evil.com", "evil.com@100.64.0.1", "100.64.0.1.evil.com", "evil.com/100.64.0.1",
            "100.64.0.1/tasks", "100.64.0.1#x", "100.64.0.1?x", "100.64.0.1\\@evil.com",
            "100.64.1", "100.64.0.0.1", "100.064.0.1", "0100.64.0.1", "0x64.64.0.1", "1681915905",
            "100.64.0.256", "100.64.0.", ".100.64.0.1", "100.64.0.-1", "100. 64.0.1", "١٠٠.64.0.1",
            "[::ffff:100.64.0.1]", "fd7a:115c:a1e0::1",
        )) {
            assertNull(text, ServerAddress.parse(text))
        }
    }
}
