// Friday for Android
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

package com.dhruvchawla.friday.link

import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test

class JsonTest {
    @Test
    fun values() {
        assertEquals(
            mapOf("a" to listOf(1L, -2.5, true, false, null), "b" to emptyMap<String, Any?>(), "c" to emptyList<Any?>()),
            Json.parse(""" { "a" : [1, -2.5, true, false, null], "b":{}, "c":[ ] } """),
        )
        assertEquals("a\"\\/\b\u000C\n\r\té😀", Json.parse(""""a\"\\\/\b\f\n\r\t\u00e9\ud83d\uDE00""""))
        assertEquals(Long.MAX_VALUE, Json.parse("9223372036854775807"))
        assertEquals(9.223372036854775808e18, Json.parse("9223372036854775808"))
    }

    @Test
    fun brokenTextIsRefused() {
        for (text in listOf(
            "", " ", "{", "[", "[1,]", "[1 2]", "{\"a\"}", "{\"a\":}", "{a:1}", "{\"a\":1,}", "{\"a\":1,\"a\":2}",
            "01", "+1", "1.", ".5", "-", "NaN", "tru", "\"a", "\"\\x\"", "\"\\u12g4\"", "\"\\u+123\"", "\"\\u12",
            "\"a\nb\"", "[] []", "null x", "[".repeat(100) + "]".repeat(100),
        )) {
            assertThrows(text, JsonException::class.java) { Json.parse(text) }
        }
    }

    @Test
    fun coreAnswers() {
        val task = Wire.tasks(
            """[{"id":3,"request":"x","state":"paused_by_moon","agent":null,"created":1,"updated":2,"result":"r","new":1}]""",
        ).single()
        assertEquals(TaskState.UNKNOWN, task.state)
        assertEquals("r", task.result)
        assertEquals(emptyList<Ask>(), Wire.asks("[]"))
        val asks = Wire.asks(
            """[{"task_id":1,"kind":"a","detail":"x"},{"task_id":2,"kind":"b","detail":"y"},{"task_id":1,"kind":"c","detail":"z"}]""",
        )
        assertEquals(listOf(1L to 2, 2L to 1), asks.map { it.taskId to it.approvals.size })
        for (bad in listOf(
            """[{"task_id":1,"kind":"a"}]""",
            """[{"task_id":1.5,"kind":"a","detail":"x"}]""",
            """[{"task_id":1,"kind":"a","detail":null}]""",
        )) {
            assertThrows(bad, JsonException::class.java) { Wire.asks(bad) }
        }
    }

    @Test
    fun tasksThatNeedTheUserComeFirst() {
        fun task(id: Long, state: TaskState) = Task(id, "", state, null, 0, null)
        val sorted = sortTasks(
            listOf(task(1, TaskState.WAITING_FOR_YOU), task(2, TaskState.DONE), task(3, TaskState.FAILED)),
        )
        assertEquals(listOf(1L, 3L, 2L), sorted.map { it.id })
    }
}
