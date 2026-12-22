// Friday for Android
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

package com.dhruvchawla.friday

import android.graphics.Color
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.repeatOnLifecycle
import com.dhruvchawla.friday.ui.FridayModel
import com.dhruvchawla.friday.ui.FridayScreen
import com.dhruvchawla.friday.ui.FridayTheme
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

class MainActivity : ComponentActivity() {
    private val model by viewModels<FridayModel>()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val bars = SystemBarStyle.dark(Color.TRANSPARENT)
        enableEdgeToEdge(bars, bars)
        // Another app drawing over this one must not steer a tap to "Approve".
        window.decorView.filterTouchesWhenObscured = true
        setContent { FridayTheme { FridayScreen(model) } }

        lifecycleScope.launch {
            repeatOnLifecycle(Lifecycle.State.RESUMED) {
                while (true) {
                    model.refresh()
                    delay(REFRESH_MS)
                }
            }
        }
    }

    private companion object {
        /** The same pace as the web dashboard. */
        const val REFRESH_MS = 4_000L
    }
}
