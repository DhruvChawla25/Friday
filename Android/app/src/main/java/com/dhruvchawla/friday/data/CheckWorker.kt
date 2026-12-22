// Friday for Android
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

package com.dhruvchawla.friday.data

import android.content.Context
import androidx.work.Constraints
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.NetworkType
import androidx.work.PeriodicWorkRequest
import androidx.work.WorkManager
import androidx.work.Worker
import androidx.work.WorkerParameters
import com.dhruvchawla.friday.FridayApp
import com.dhruvchawla.friday.link.FridayException
import com.dhruvchawla.friday.link.seenAfter
import com.dhruvchawla.friday.link.whatIsNew
import java.util.concurrent.TimeUnit

/** Asks Core every 15 minutes (Android's shortest interval) what is new. */
class CheckWorker(context: Context, params: WorkerParameters) : Worker(context, params) {
    override fun doWork(): Result {
        val app = applicationContext as FridayApp
        // Nothing counts as seen while notifications are off.
        if (!app.notifier.allowed) return Result.success()
        val client = app.link.client() ?: return Result.success()
        val now = try {
            client.snapshot()
        } catch (_: FridayException) {
            return Result.success() // the next round tries again; the app shows why
        }
        // Forgotten or stopped while the call was on its way.
        if (isStopped) return Result.success()
        val news = whatIsNew(app.link.seen, now)
        app.notifier.post(news)
        app.notifier.clearAnswered(now)
        app.link.seen = seenAfter(now)
        return Result.success()
    }

    companion object {
        private const val NAME = "check"

        fun start(context: Context) {
            val request = PeriodicWorkRequest.Builder(CheckWorker::class.java, 15, TimeUnit.MINUTES)
                .setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build())
                .build()
            WorkManager.getInstance(context)
                .enqueueUniquePeriodicWork(NAME, ExistingPeriodicWorkPolicy.KEEP, request)
        }

        fun stop(context: Context) {
            WorkManager.getInstance(context).cancelUniqueWork(NAME)
        }
    }
}
