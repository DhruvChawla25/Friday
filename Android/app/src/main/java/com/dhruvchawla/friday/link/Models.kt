// Friday for Android
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

package com.dhruvchawla.friday.link

/** Core's task states (`core/src/tasks.rs`). A newer Core may send others. */
enum class TaskState(val wire: String) {
    QUEUED("queued"),
    PLANNING("planning"),
    WAITING_FOR_YOU("waiting_for_you"),
    RUNNING("running"),
    CHECKING("checking"),
    DONE("done"),
    FAILED("failed"),
    CANCELLED("cancelled"),
    UNKNOWN("");

    companion object {
        fun of(wire: String) = entries.firstOrNull { it.wire == wire } ?: UNKNOWN
    }
}

data class Task(
    val id: Long,
    val request: String,
    val state: TaskState,
    val agent: String?,
    /** Unix seconds. */
    val updated: Long,
    val result: String?,
)

/** One action that waits for the user, exactly as Core describes it. */
data class Approval(val taskId: Long, val kind: String, val detail: String)

/**
 * Everything one task is waiting for. Core answers a task's approvals all at
 * once, so they are always shown and answered together.
 */
data class Ask(val taskId: Long, val approvals: List<Approval>)

data class Snapshot(val tasks: List<Task>, val asks: List<Ask>)

/** Turns Core's answers into models. A missing or wrong field is an error, never a guess. */
object Wire {
    fun tasks(json: String): List<Task> = objects(json).map { o ->
        Task(
            id = o.long("id"),
            request = o.text("request"),
            state = TaskState.of(o.text("state")),
            agent = o.optional("agent"),
            updated = o.long("updated"),
            result = o.optional("result"),
        )
    }

    fun asks(json: String): List<Ask> = objects(json)
        .map { Approval(it.long("task_id"), it.text("kind"), it.text("detail")) }
        .groupBy { it.taskId }
        .map { (id, list) -> Ask(id, list) }

    private fun objects(json: String): List<Map<*, *>> {
        val list = Json.parse(json) as? List<*> ?: throw JsonException("not a list")
        return list.map { it as? Map<*, *> ?: throw JsonException("not an object") }
    }

    private fun Map<*, *>.long(name: String) =
        this[name] as? Long ?: throw JsonException("$name is not a whole number")

    private fun Map<*, *>.text(name: String) =
        this[name] as? String ?: throw JsonException("$name is not text")

    private fun Map<*, *>.optional(name: String) = if (this[name] == null) null else text(name)
}

/** Tasks that need the user first, then the newest. */
fun sortTasks(tasks: List<Task>): List<Task> =
    tasks.sortedWith(compareBy<Task> { it.state != TaskState.WAITING_FOR_YOU }.thenByDescending { it.id })
