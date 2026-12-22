// Friday for Android
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

package com.dhruvchawla.friday.link

import java.io.BufferedInputStream
import java.net.HttpURLConnection
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.Proxy
import java.net.ServerSocket
import java.util.Collections
import kotlin.concurrent.thread

data class Received(val line: String, val headers: Map<String, String>)

/**
 * A server on 127.0.0.1 that answers like Core. The client only ever knows a
 * Tailscale address, so [opener] uses this server as its HTTP proxy.
 */
class FakeCore(private val answer: (Received) -> Pair<Int, String>) : AutoCloseable {
    private val socket = ServerSocket(0, 50, InetAddress.getLoopbackAddress())
    val received: MutableList<Received> = Collections.synchronizedList(mutableListOf())

    val opener = Opener { url ->
        val here = InetSocketAddress(socket.inetAddress, socket.localPort)
        url.openConnection(Proxy(Proxy.Type.HTTP, here)) as HttpURLConnection
    }

    init {
        thread(isDaemon = true) {
            while (true) {
                val connection = try {
                    socket.accept()
                } catch (_: java.io.IOException) {
                    return@thread
                }
                connection.use {
                    val request = read(BufferedInputStream(it.getInputStream()))
                    received += request
                    val (status, body) = answer(request)
                    val bytes = body.toByteArray()
                    val extra = if (status in 300..399) "Location: http://100.99.99.99/\r\n" else ""
                    it.getOutputStream().write(
                        "HTTP/1.1 $status X\r\nContent-Type: application/json\r\n${extra}Content-Length: ${bytes.size}\r\nConnection: close\r\n\r\n"
                            .toByteArray() + bytes,
                    )
                }
            }
        }
    }

    private fun read(input: BufferedInputStream): Received {
        val head = StringBuilder()
        while (!head.endsWith("\r\n\r\n")) {
            val b = input.read()
            if (b < 0) break
            head.append(b.toChar())
        }
        val lines = head.trim().lines()
        val headers = lines.drop(1).associate { it.substringBefore(':').lowercase() to it.substringAfter(':').trim() }
        return Received(lines.first().replace(Regex("http://[^/]+"), "").substringBeforeLast(' '), headers)
    }

    override fun close() = socket.close()
}
