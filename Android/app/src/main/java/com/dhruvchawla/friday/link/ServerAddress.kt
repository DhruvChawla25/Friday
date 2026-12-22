// Friday for Android
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

package com.dhruvchawla.friday.link

import java.net.URL

/**
 * Where Friday Core listens: a Tailscale IPv4 address and a port. The only way
 * to get one is [parse], so no other address can ever reach the client.
 */
@ConsistentCopyVisibility
data class ServerAddress private constructor(val ip: String, val port: Int) {
    /** What the user typed, in one form: `100.101.102.103:7341`. */
    override fun toString() = "$ip:$port"

    fun url(path: String) = URL("http://$ip:$port$path")

    companion object {
        const val DEFAULT_PORT = 7341

        /**
         * Reads `100.101.102.103`, with an optional `http://` and port. Names are
         * refused: a name can be made to point anywhere, a number cannot.
         */
        fun parse(text: String): ServerAddress? {
            val bare = text.trim().removePrefix("http://").removeSuffix("/")
            val parts = bare.split(":")
            if (parts.size > 2 || !isTailnet(parts[0])) return null
            val port = if (parts.size == 1) DEFAULT_PORT else number(parts[1], 65535) ?: return null
            return if (port == 0) null else ServerAddress(parts[0], port)
        }

        /** Tailscale gives every device an address in 100.64.0.0/10. */
        fun isTailnet(ip: String): Boolean {
            val octets = ip.split(".").map { number(it, 255) ?: return false }
            return octets.size == 4 && octets[0] == 100 && octets[1] in 64..127
        }

        /**
         * Plain digits only. A leading zero is refused, because some parsers read
         * `0100` as octal and would connect somewhere else.
         */
        private fun number(text: String, max: Int): Int? {
            if (text.isEmpty() || text.length > 5 || text.any { it !in '0'..'9' }) return null
            if (text.length > 1 && text[0] == '0') return null
            return text.toInt().takeIf { it <= max }
        }
    }
}

/** Core's bearer token. It never appears in a log or an error by accident. */
class Token private constructor(internal val secret: String) {
    override fun toString() = "Token(hidden)"

    companion object {
        /** Core makes 48 hex digits and accepts 32 characters or more. */
        fun parse(text: String): Token? {
            val t = text.trim()
            return if (t.length in 32..256 && t.all { it in '!'..'~' }) Token(t) else null
        }
    }
}
