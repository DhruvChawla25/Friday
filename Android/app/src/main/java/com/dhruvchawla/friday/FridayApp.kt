// Friday for Android
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

package com.dhruvchawla.friday

import android.app.Application
import com.dhruvchawla.friday.data.Link
import com.dhruvchawla.friday.data.Notifier

class FridayApp : Application() {
    val link by lazy { Link(this) }
    val notifier by lazy { Notifier(this) }

    override fun onCreate() {
        super.onCreate()
        notifier.createChannels()
    }
}
