// Friday for Android
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

package com.dhruvchawla.friday.link

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class NewsTest {
    private fun ask(id: Long, detail: String = "vercel", kind: String = "deploy") =
        Ask(id, listOf(Approval(id, kind, detail)))

    private fun task(id: Long, state: TaskState, updated: Long = 1) = Task(id, "x", state, null, updated, null)

    private val nothing = Snapshot(emptyList(), emptyList())

    @Test
    fun theFirstTimeOnlyApprovalsAreNew() {
        val now = Snapshot(listOf(task(1, TaskState.FAILED)), listOf(ask(2)))
        val news = whatIsNew(null, now)
        assertEquals(listOf(ask(2)), news.asks)
        assertEquals(emptyList<Task>(), news.failures)
    }

    @Test
    fun nothingIsReportedTwice() {
        val now = Snapshot(listOf(task(1, TaskState.FAILED)), listOf(ask(2)))
        assertFalse(whatIsNew(seenAfter(nothing), now).isEmpty)
        assertTrue(whatIsNew(seenAfter(now), now).isEmpty)
    }

    @Test
    fun onlyFailuresCountAmongTasks() {
        val now = Snapshot(TaskState.entries.mapIndexed { i, s -> task(i.toLong(), s) }, emptyList())
        assertEquals(listOf(TaskState.FAILED), whatIsNew(seenAfter(nothing), now).failures.map { it.state })
    }

    @Test
    fun anotherRequestOfTheSameTaskIsNew() {
        val seen = seenAfter(Snapshot(emptyList(), listOf(ask(2))))
        for (other in listOf(ask(2, "vercel --prod"), ask(2, kind = "spend"), ask(3))) {
            assertEquals(listOf(other), whatIsNew(seen, Snapshot(emptyList(), listOf(other))).asks)
        }
    }

    @Test
    fun anApprovalThatComesBackIsNewAgain() {
        val waiting = Snapshot(emptyList(), listOf(ask(2)))
        assertEquals(listOf(ask(2)), whatIsNew(seenAfter(nothing), waiting).asks)
    }

    @Test
    fun aReusedTaskNumberIsNew() {
        val seen = seenAfter(Snapshot(listOf(task(1, TaskState.FAILED, updated = 5)), emptyList()))
        assertFalse(whatIsNew(seen, Snapshot(listOf(task(1, TaskState.FAILED, updated = 9)), emptyList())).isEmpty)
    }

    @Test
    fun detailsAreNotKept() {
        val seen = seenAfter(Snapshot(emptyList(), listOf(ask(2, "secret-host"))))
        assertFalse(seen.toString().contains("secret-host"))
    }
}
