// Friday for Android
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

package com.dhruvchawla.friday.ui

import android.text.format.DateUtils
import androidx.annotation.StringRes
import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource
import com.dhruvchawla.friday.R
import com.dhruvchawla.friday.link.Problem
import com.dhruvchawla.friday.link.TaskState
import com.dhruvchawla.friday.link.visible

@StringRes
fun Problem.message(): Int = when (this) {
    Problem.TAILSCALE_OFF -> R.string.problem_tailscale
    Problem.OFFLINE -> R.string.problem_offline
    Problem.WRONG_TOKEN -> R.string.problem_token
    Problem.REFUSED -> R.string.problem_refused
    Problem.NOT_WAITING -> R.string.problem_not_waiting
    Problem.CHANGED -> R.string.problem_changed
    Problem.SERVER -> R.string.problem_server
}

@StringRes
fun SetupError.message(): Int = when (this) {
    SetupError.ADDRESS -> R.string.setup_bad_address
    SetupError.TOKEN -> R.string.setup_bad_token
    SetupError.KEYSTORE -> R.string.setup_keystore
}

@StringRes
fun TaskState.label(): Int = when (this) {
    TaskState.QUEUED -> R.string.state_queued
    TaskState.PLANNING -> R.string.state_planning
    TaskState.WAITING_FOR_YOU -> R.string.state_waiting
    TaskState.RUNNING -> R.string.state_running
    TaskState.CHECKING -> R.string.state_checking
    TaskState.DONE -> R.string.state_done
    TaskState.FAILED -> R.string.state_failed
    TaskState.CANCELLED -> R.string.state_cancelled
    TaskState.UNKNOWN -> R.string.state_unknown
}

/** The kinds in `core/src/approvals.rs`; a newer one shows under its own name. */
@Composable
fun kindLabel(kind: String): String = when (kind) {
    "deploy" -> stringResource(R.string.kind_deploy)
    "spend" -> stringResource(R.string.kind_spend)
    "delete_outside_task" -> stringResource(R.string.kind_delete)
    "install" -> stringResource(R.string.kind_install)
    "push_to_main" -> stringResource(R.string.kind_push)
    "first_key_use" -> stringResource(R.string.kind_key)
    "new_host" -> stringResource(R.string.kind_host)
    else -> visible(kind)
}

fun age(unixSeconds: Long): String = DateUtils.getRelativeTimeSpanString(
    unixSeconds * 1000,
    System.currentTimeMillis(),
    DateUtils.MINUTE_IN_MILLIS,
).toString()
