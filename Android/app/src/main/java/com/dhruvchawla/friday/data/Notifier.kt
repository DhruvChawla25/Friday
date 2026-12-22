// Friday for Android
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

package com.dhruvchawla.friday.data

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import com.dhruvchawla.friday.MainActivity
import com.dhruvchawla.friday.R
import com.dhruvchawla.friday.link.News
import com.dhruvchawla.friday.link.Snapshot

/**
 * Says that something waits, never what: the lock screen, a watch or a car
 * would show it too. A phone that hides sensitive notifications when locked
 * hides the task number as well. There is no approve button here; answering
 * happens in the app.
 */
class Notifier(private val context: Context) {
    private val manager = context.getSystemService(NotificationManager::class.java)

    fun createChannels() {
        channel(APPROVALS, R.string.channel_approvals, NotificationManager.IMPORTANCE_HIGH)
        channel(FAILURES, R.string.channel_failures, NotificationManager.IMPORTANCE_DEFAULT)
    }

    val allowed: Boolean get() = manager.areNotificationsEnabled()

    fun post(news: News) {
        for (ask in news.asks) {
            post(APPROVALS, ask.taskId, R.string.notify_approval, R.string.notify_approval_text)
        }
        for (task in news.failures) {
            post(FAILURES, task.id, R.string.notify_failure, R.string.notify_failure_text)
        }
    }

    /** Takes away approvals that were answered somewhere else. */
    fun clearAnswered(now: Snapshot) {
        val waiting = now.asks.map { it.taskId.toInt() }.toSet()
        manager.activeNotifications
            .filter { it.tag == APPROVALS && it.id !in waiting }
            .forEach { manager.cancel(it.tag, it.id) }
    }

    fun clearAll() = manager.cancelAll()

    private fun channel(id: String, name: Int, importance: Int) {
        val channel = NotificationChannel(id, context.getString(name), importance)
        channel.lockscreenVisibility = Notification.VISIBILITY_PRIVATE
        manager.createNotificationChannel(channel)
    }

    private fun post(channel: String, taskId: Long, title: Int, text: Int) {
        val public = builder(channel, title).build()
        val full = builder(channel, title)
            .setContentText(context.getString(text, taskId))
            .setVisibility(Notification.VISIBILITY_PRIVATE)
            .setPublicVersion(public)
            .build()
        manager.notify(channel, taskId.toInt(), full)
    }

    private fun builder(channel: String, title: Int): Notification.Builder {
        val open = Intent(context, MainActivity::class.java)
        return Notification.Builder(context, channel)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle(context.getString(title))
            .setContentIntent(PendingIntent.getActivity(context, 0, open, PendingIntent.FLAG_IMMUTABLE))
            .setAutoCancel(true)
            .setOnlyAlertOnce(true)
    }

    private companion object {
        const val APPROVALS = "approvals"
        const val FAILURES = "failures"
    }
}
