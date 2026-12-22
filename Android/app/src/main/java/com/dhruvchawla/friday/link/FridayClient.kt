// Friday for Android
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

package com.dhruvchawla.friday.link

import java.io.ByteArrayOutputStream
import java.io.IOException
import java.io.InputStream
import java.net.HttpURLConnection
import java.net.URL

/** Why a call did not work, in terms the screen can explain. */
enum class Problem {
    /** Tailscale is off on this phone; nothing was sent. */
    TAILSCALE_OFF,

    /** No answer from Core. */
    OFFLINE,

    /** Core did not accept the token. */
    WRONG_TOKEN,

    /** Core does not answer under this address. */
    REFUSED,

    /** Someone answered already, or the task moved on. */
    NOT_WAITING,

    /** The task now asks for something else than what was on the screen. */
    CHANGED,

    /** An error, or an answer this app does not understand. */
    SERVER,
}

class FridayException(val problem: Problem) : Exception(problem.name)

/** Thrown by an [Opener] before anything is sent when Tailscale is not on. */
class TailscaleOffException : IOException("Tailscale is off")

/** Opens a connection. The app's goes through Tailscale only; tests use their own. */
fun interface Opener {
    @Throws(IOException::class)
    fun open(url: URL): HttpURLConnection
}

enum class Decision(val path: String) { APPROVE("approve"), REJECT("reject") }

/** Friday Core's API (`core/src/api.rs`), as far as the phone needs it. Calls block. */
class FridayClient(
    private val address: ServerAddress,
    private val token: Token,
    private val opener: Opener,
) {
    fun snapshot() = Snapshot(read("/tasks", Wire::tasks), asks())

    fun asks(): List<Ask> = read("/approvals", Wire::asks)

    /**
     * Answers what the user saw. Core's endpoint answers whatever the task is
     * waiting for at that moment, so this first checks that it is still the same.
     */
    fun answer(shown: Ask, decision: Decision) {
        val current = asks().firstOrNull { it.taskId == shown.taskId }
            ?: throw FridayException(Problem.NOT_WAITING)
        if (current != shown) throw FridayException(Problem.CHANGED)
        val status = call("POST", "/tasks/${shown.taskId}/${decision.path}").first
        if (status == 404 || status == 409) throw FridayException(Problem.NOT_WAITING)
        check(status)
    }

    private fun <T> read(path: String, parse: (String) -> T): T {
        val (status, body) = call("GET", path)
        check(status)
        return try {
            parse(body)
        } catch (_: JsonException) {
            throw FridayException(Problem.SERVER)
        }
    }

    private fun check(status: Int) {
        when (status) {
            in 200..299 -> return
            401 -> throw FridayException(Problem.WRONG_TOKEN)
            403 -> throw FridayException(Problem.REFUSED)
            else -> throw FridayException(Problem.SERVER)
        }
    }

    private fun call(method: String, path: String): Pair<Int, String> {
        try {
            val c = opener.open(address.url(path))
            try {
                c.requestMethod = method
                c.connectTimeout = CONNECT_MS
                c.readTimeout = READ_MS
                c.useCaches = false
                // A redirect could carry the token to another address.
                c.instanceFollowRedirects = false
                c.setRequestProperty("Authorization", "Bearer ${token.secret}")
                c.setRequestProperty("Accept", "application/json")
                if (method == "POST") {
                    // A fixed length also stops the system from quietly sending it twice.
                    c.doOutput = true
                    c.setFixedLengthStreamingMode(0)
                    c.outputStream.close()
                }
                val status = c.responseCode
                val body = if (status in 200..299) c.inputStream.use(::readAll) else ""
                return status to body
            } finally {
                c.disconnect()
            }
        } catch (_: TailscaleOffException) {
            throw FridayException(Problem.TAILSCALE_OFF)
        } catch (_: IOException) {
            // The cause is dropped on purpose: nothing about the request gets logged.
            throw FridayException(Problem.OFFLINE)
        }
    }

    private fun readAll(input: InputStream): String {
        val out = ByteArrayOutputStream()
        val buffer = ByteArray(16 * 1024)
        while (true) {
            val n = input.read(buffer)
            if (n < 0) return out.toString("UTF-8")
            out.write(buffer, 0, n)
            if (out.size() > MAX_BODY) throw FridayException(Problem.SERVER)
        }
    }

    companion object {
        private const val CONNECT_MS = 8_000
        private const val READ_MS = 15_000
        const val MAX_BODY = 8 * 1024 * 1024
    }
}
