// Friday for Android
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

package com.dhruvchawla.friday.link

import java.security.MessageDigest

/**
 * What the user already knows about. Approvals are kept as hashes, so the
 * details do not lie around in the app's settings.
 */
data class Seen(val asks: Set<String>, val failures: Set<String>)

data class News(val asks: List<Ask>, val failures: List<Task>) {
    val isEmpty get() = asks.isEmpty() && failures.isEmpty()
}

/**
 * Compares Core's state with what was [seen]. The first time (`null`), approvals
 * still count as new because they still wait; old failures do not.
 */
fun whatIsNew(seen: Seen?, now: Snapshot): News = News(
    asks = now.asks.filter { seen == null || key(it) !in seen.asks },
    failures = if (seen == null) emptyList() else failed(now).filter { key(it) !in seen.failures },
)

/** Only what is there now: an approval that comes back later is new again. */
fun seenAfter(now: Snapshot) = Seen(
    asks = now.asks.map(::key).toSet(),
    failures = failed(now).map(::key).toSet(),
)

private fun failed(now: Snapshot) = now.tasks.filter { it.state == TaskState.FAILED }

private fun key(task: Task) = "${task.id}:${task.updated}"

private fun key(ask: Ask): String {
    val digest = MessageDigest.getInstance("SHA-256")
    // Lengths in front, so two different approvals never give the same bytes.
    for (part in ask.approvals.flatMap { listOf(it.kind, it.detail) }) {
        val bytes = part.toByteArray()
        digest.update("${bytes.size}:".toByteArray())
        digest.update(bytes)
    }
    return "${ask.taskId}:" + digest.digest().joinToString("") { "%02x".format(java.util.Locale.ROOT, it) }
}
