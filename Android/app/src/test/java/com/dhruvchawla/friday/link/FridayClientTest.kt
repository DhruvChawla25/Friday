// Friday for Android
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

package com.dhruvchawla.friday.link

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

private const val SECRET = "0123456789abcdef0123456789abcdef0123456789abcdef"
private const val DEPLOY = """[{"task_id":7,"kind":"deploy","detail":"vercel deploy --prod"}]"""
private const val TASKS =
    """[{"id":7,"request":"build a site","state":"waiting_for_you","agent":"claude","created":1,"updated":2,"result":null}]"""

class FridayClientTest {
    private val address = ServerAddress.parse("100.101.102.103")!!
    private val token = Token.parse(SECRET)!!
    private val shown = Ask(7, listOf(Approval(7, "deploy", "vercel deploy --prod")))

    private fun client(core: FakeCore) = FridayClient(address, token, core.opener)

    private fun problem(block: () -> Unit) = assertThrows(FridayException::class.java) { block() }.problem

    @Test
    fun readsTasksAndApprovalsWithTokenAndHost() {
        FakeCore { 200 to if (it.line == "GET /tasks") TASKS else DEPLOY }.use { core ->
            val now = client(core).snapshot()
            assertEquals(Task(7, "build a site", TaskState.WAITING_FOR_YOU, "claude", 2, null), now.tasks.single())
            assertEquals(shown, now.asks.single())
            assertEquals(listOf("GET /tasks", "GET /approvals"), core.received.map { it.line })
            for (request in core.received) {
                assertEquals("Bearer $SECRET", request.headers["authorization"])
                assertEquals("100.101.102.103:7341", request.headers["host"])
            }
        }
    }

    @Test
    fun answersWhatWasShown() {
        for (decision in Decision.entries) {
            FakeCore { 200 to if (it.line.startsWith("GET")) DEPLOY else "{}" }.use { core ->
                client(core).answer(shown, decision)
                assertEquals(
                    listOf("GET /approvals", "POST /tasks/7/${decision.path}"),
                    core.received.map { it.line },
                )
                assertEquals("0", core.received.last().headers["content-length"])
            }
        }
    }

    @Test
    fun neverAnswersSomethingElse() {
        val changed = DEPLOY.replace("--prod", "--prod --scope other")
        val more = """[{"task_id":7,"kind":"deploy","detail":"vercel deploy --prod"},{"task_id":7,"kind":"spend","detail":"x"}]"""
        for ((pending, expected) in listOf(
            changed to Problem.CHANGED,
            more to Problem.CHANGED,
            "[]" to Problem.NOT_WAITING,
            DEPLOY.replace("7", "8") to Problem.NOT_WAITING,
        )) {
            FakeCore { 200 to pending }.use { core ->
                assertEquals(expected, problem { client(core).answer(shown, Decision.APPROVE) })
                assertFalse(core.received.any { it.line.startsWith("POST") })
            }
        }
    }

    @Test
    fun anAnswerThatComesTooLate() {
        for (status in listOf(404, 409)) {
            FakeCore { if (it.line.startsWith("GET")) 200 to DEPLOY else status to "{}" }.use { core ->
                assertEquals(Problem.NOT_WAITING, problem { client(core).answer(shown, Decision.APPROVE) })
            }
        }
    }

    @Test
    fun aRefusedAnswerIsNotReportedAsDone() {
        for ((status, expected) in listOf(401 to Problem.WRONG_TOKEN, 403 to Problem.REFUSED, 500 to Problem.SERVER)) {
            FakeCore { if (it.line.startsWith("GET")) 200 to DEPLOY else status to "{}" }.use { core ->
                assertEquals(expected, problem { client(core).answer(shown, Decision.APPROVE) })
                assertEquals("sent once", 1, core.received.count { it.line.startsWith("POST") })
            }
        }
    }

    @Test
    fun failuresHaveAReason() {
        for ((status, expected) in listOf(
            401 to Problem.WRONG_TOKEN,
            403 to Problem.REFUSED,
            404 to Problem.SERVER,
            500 to Problem.SERVER,
        )) {
            FakeCore { status to """{"error":"x"}""" }.use { core ->
                assertEquals(expected, problem { client(core).snapshot() })
            }
        }
        for (body in listOf("", "<html>", "{}", "[1]", """[{"id":"7"}]""")) {
            FakeCore { 200 to body }.use { core -> assertEquals(body, Problem.SERVER, problem { client(core).snapshot() }) }
        }
    }

    @Test
    fun aRedirectIsNotFollowed() {
        FakeCore { 302 to "" }.use { core ->
            assertEquals(Problem.SERVER, problem { client(core).asks() })
            assertEquals(1, core.received.size)
        }
    }

    @Test
    fun aHugeAnswerIsRefused() {
        FakeCore { 200 to " ".repeat(FridayClient.MAX_BODY + 1) + "[]" }.use { core ->
            assertEquals(Problem.SERVER, problem { client(core).asks() })
        }
    }

    @Test
    fun noServerAndNoTailscale() {
        val gone = FakeCore { 200 to "[]" }.also { it.close() }
        assertEquals(Problem.OFFLINE, problem { client(gone).asks() })
        val off = FridayClient(address, token) { throw TailscaleOffException() }
        assertEquals(Problem.TAILSCALE_OFF, problem { off.asks() })
    }

    @Test
    fun theTokenDoesNotLeakIntoText() {
        val error = assertThrows(FridayException::class.java) {
            FridayClient(address, token) { throw java.io.IOException("Bearer $SECRET") }.asks()
        }
        assertFalse(error.stackTraceToString().contains(SECRET))
        assertFalse(token.toString().contains(SECRET))
        assertTrue(Token.parse(" $SECRET\n") != null)
        assertEquals(null, Token.parse("short"))
        assertEquals(null, Token.parse(SECRET + "\r\nHost: evil"))
    }
}
