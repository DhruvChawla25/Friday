// Friday for Android
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

package com.dhruvchawla.friday.ui

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

private val Orange = Color(0xFFFF7A14)
private val Amber = Color(0xFFFFBD52)
private val Ink = Color(0xFF0C0907)
private val InkRaised = Color(0xFF17110D)
private val Badge = Color(0xFFFF4D6B)

/** The Mac app's colours (`Mac/Friday/Design/Theme.swift`); dark only, as there. */
private val Colors = darkColorScheme(
    primary = Orange,
    onPrimary = Ink,
    secondary = Amber,
    onSecondary = Ink,
    background = Ink,
    onBackground = Color.White,
    surface = Ink,
    onSurface = Color.White,
    onSurfaceVariant = Color(0xFFC9BDB4),
    surfaceContainerHighest = InkRaised,
    error = Badge,
    onError = Ink,
)

@Composable
fun FridayTheme(content: @Composable () -> Unit) = MaterialTheme(colorScheme = Colors, content = content)
