// Friday for Android
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

package com.dhruvchawla.friday.ui

import android.Manifest
import android.os.Build
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.dhruvchawla.friday.R
import com.dhruvchawla.friday.link.Ask
import com.dhruvchawla.friday.link.Decision
import com.dhruvchawla.friday.link.Problem
import com.dhruvchawla.friday.link.Task
import com.dhruvchawla.friday.link.TaskState
import com.dhruvchawla.friday.link.sortTasks
import com.dhruvchawla.friday.link.visible

@Composable
fun FridayScreen(model: FridayModel) {
    val state by model.state.collectAsState()
    Surface(Modifier.fillMaxSize()) {
        Box(Modifier.safeDrawingPadding()) {
            val question = state.question
            when {
                state.linked == null -> Unit // reading the saved connection
                state.linked == false -> Setup(state, model::connect)
                question != null -> Confirm(state, question, model::confirm, model::back)
                else -> Home(state, model)
            }
        }
    }
}

@Composable
private fun Setup(state: UiState, connect: (String, String) -> Unit) {
    var address by rememberSaveable { mutableStateOf("") }
    // Not saveable: Android would write the token to disk with the screen's state.
    var token by remember { mutableStateOf("") }
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(20.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Title(stringResource(R.string.setup_title))
        Text(stringResource(R.string.setup_text))
        OutlinedTextField(
            value = address,
            onValueChange = { address = it },
            label = { Text(stringResource(R.string.setup_address)) },
            placeholder = { Text(stringResource(R.string.setup_address_example)) },
            singleLine = true,
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, autoCorrectEnabled = false),
            modifier = Modifier.fillMaxWidth(),
        )
        OutlinedTextField(
            value = token,
            onValueChange = { token = it },
            label = { Text(stringResource(R.string.setup_token)) },
            singleLine = true,
            visualTransformation = PasswordVisualTransformation(),
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password, autoCorrectEnabled = false),
            modifier = Modifier.fillMaxWidth(),
        )
        val error = state.setupError?.message() ?: state.problem?.message()
        if (error != null) Text(stringResource(error), color = MaterialTheme.colorScheme.error)
        Button(
            onClick = { connect(address, token) },
            enabled = !state.busy && address.isNotBlank() && token.isNotBlank(),
        ) {
            Text(stringResource(if (state.busy) R.string.setup_checking else R.string.setup_connect))
        }
    }
}

@Composable
private fun Home(state: UiState, model: FridayModel) {
    AskForNotifications()
    val snapshot = state.snapshot
    LazyColumn(
        Modifier.fillMaxSize().padding(horizontal = 20.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        item {
            Row(Modifier.fillMaxWidth().padding(top = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Title(stringResource(R.string.app_name))
                    Quiet(state.address)
                }
                TextButton(onClick = model::forget) { Text(stringResource(R.string.forget)) }
            }
        }
        state.answerProblem?.let { problem ->
            item {
                Card(Modifier.fillMaxWidth()) {
                    Row(Modifier.padding(16.dp), verticalAlignment = Alignment.CenterVertically) {
                        val text = if (problem.unsure()) R.string.answer_unsure else problem.message()
                        Text(stringResource(text), Modifier.weight(1f), color = MaterialTheme.colorScheme.error)
                        TextButton(onClick = model::dismissAnswerProblem) { Text(stringResource(R.string.ok)) }
                    }
                }
            }
        }
        state.problem?.let { problem ->
            item { Text(stringResource(problem.message()), color = MaterialTheme.colorScheme.error) }
        }
        if (snapshot == null) {
            if (state.problem == null) item { Quiet(stringResource(R.string.loading)) }
            return@LazyColumn
        }
        item { Section(stringResource(R.string.approvals)) }
        if (snapshot.asks.isEmpty()) item { Quiet(stringResource(R.string.approvals_none)) }
        items(snapshot.asks, key = { "ask-${it.taskId}" }) { ask -> AskCard(ask, model::ask) }
        item { Section(stringResource(R.string.tasks)) }
        if (snapshot.tasks.isEmpty()) item { Quiet(stringResource(R.string.tasks_none)) }
        items(sortTasks(snapshot.tasks), key = { "task-${it.id}" }) { TaskCard(it) }
    }
}

/** No answer to a sent answer: it may have arrived. */
private fun Problem.unsure() =
    this == Problem.OFFLINE || this == Problem.SERVER

@Composable
private fun AskForNotifications() {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {}
    // Android shows this at most twice, and not at all once it is allowed.
    LaunchedEffect(Unit) { launcher.launch(Manifest.permission.POST_NOTIFICATIONS) }
}

@Composable
private fun AskCard(ask: Ask, answer: (Ask, Decision) -> Unit) {
    Card(Modifier.fillMaxWidth()) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Quiet(stringResource(R.string.task_number, ask.taskId))
            Details(ask)
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                Button(onClick = { answer(ask, Decision.APPROVE) }) {
                    Text(stringResource(R.string.approve_ask))
                }
                OutlinedButton(onClick = { answer(ask, Decision.REJECT) }) {
                    Text(stringResource(R.string.reject_ask))
                }
            }
        }
    }
}

/** Everything that is being approved, in full and with nothing hidden. */
@Composable
private fun Details(ask: Ask) {
    for (approval in ask.approvals) {
        Text(kindLabel(approval.kind), style = MaterialTheme.typography.titleMedium)
        Text(visible(approval.detail), fontFamily = FontFamily.Monospace)
    }
}

/** A whole screen rather than a dialog, so a long command is never cut off. */
@Composable
private fun Confirm(state: UiState, question: Question, confirm: () -> Unit, back: () -> Unit) {
    BackHandler(onBack = back)
    val approve = question.decision == Decision.APPROVE
    val request = state.snapshot?.tasks?.firstOrNull { it.id == question.ask.taskId }?.request
    Column(Modifier.fillMaxSize().padding(20.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
        Title(stringResource(if (approve) R.string.approve_title else R.string.reject_title))
        Column(
            Modifier.weight(1f).verticalScroll(rememberScrollState()),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Details(question.ask)
            Quiet(stringResource(R.string.task_number, question.ask.taskId))
            if (request != null) Quiet(visible(request))
        }
        Text(stringResource(if (approve) R.string.approve_effect else R.string.reject_effect))
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            OutlinedButton(onClick = back, enabled = !state.busy) { Text(stringResource(R.string.back)) }
            val colors = if (approve) {
                ButtonDefaults.buttonColors()
            } else {
                ButtonDefaults.buttonColors(
                    containerColor = MaterialTheme.colorScheme.error,
                    contentColor = MaterialTheme.colorScheme.onError,
                )
            }
            Button(onClick = confirm, enabled = !state.busy, colors = colors) {
                Text(stringResource(if (approve) R.string.approve else R.string.reject))
            }
        }
    }
}

@Composable
private fun TaskCard(task: Task) {
    var open by rememberSaveable(task.id) { mutableStateOf(false) }
    Card(onClick = { open = !open }, modifier = Modifier.fillMaxWidth()) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            val color = when (task.state) {
                TaskState.WAITING_FOR_YOU -> MaterialTheme.colorScheme.primary
                TaskState.FAILED -> MaterialTheme.colorScheme.error
                else -> MaterialTheme.colorScheme.secondary
            }
            Text(stringResource(task.state.label()), color = color, style = MaterialTheme.typography.labelLarge)
            val lines = if (open) Int.MAX_VALUE else 3
            Text(task.request, maxLines = lines, overflow = TextOverflow.Ellipsis)
            task.result?.let { Text(it, maxLines = lines, overflow = TextOverflow.Ellipsis, color = MaterialTheme.colorScheme.onSurfaceVariant) }
            val agent = task.agent ?: stringResource(R.string.no_agent)
            Quiet(stringResource(R.string.task_meta, task.id, agent, age(task.updated)))
        }
    }
}

@Composable
private fun Title(text: String) =
    Text(text, Modifier.semantics { heading() }, style = MaterialTheme.typography.headlineMedium)

@Composable
private fun Section(text: String) =
    Text(text, Modifier.padding(top = 12.dp).semantics { heading() }, style = MaterialTheme.typography.titleLarge)

@Composable
private fun Quiet(text: String) =
    Text(text, color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
