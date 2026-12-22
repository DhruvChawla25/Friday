// Friday for Android
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

package com.dhruvchawla.friday.ui

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.dhruvchawla.friday.FridayApp
import com.dhruvchawla.friday.data.CheckWorker
import com.dhruvchawla.friday.link.Ask
import com.dhruvchawla.friday.link.Decision
import com.dhruvchawla.friday.link.FridayClient
import com.dhruvchawla.friday.link.FridayException
import com.dhruvchawla.friday.link.Problem
import com.dhruvchawla.friday.link.ServerAddress
import com.dhruvchawla.friday.link.Snapshot
import com.dhruvchawla.friday.link.Token
import com.dhruvchawla.friday.link.seenAfter
import java.security.GeneralSecurityException
import java.security.ProviderException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Why the setup form did not go through. */
enum class SetupError { ADDRESS, TOKEN, KEYSTORE }

/** An answer the user is about to give, with exactly what they were shown. */
data class Question(val ask: Ask, val decision: Decision)

data class UiState(
    val linked: Boolean? = null,
    val address: String = "",
    val busy: Boolean = false,
    val setupError: SetupError? = null,
    val snapshot: Snapshot? = null,
    /** Why the last read failed; the next one that works clears it. */
    val problem: Problem? = null,
    /** Why the last answer failed; it stays until the user has read it. */
    val answerProblem: Problem? = null,
    val question: Question? = null,
)

class FridayModel(app: Application) : AndroidViewModel(app) {
    private val friday = app as FridayApp
    private var client: FridayClient? = null
    private val mutable = MutableStateFlow(UiState())
    val state: StateFlow<UiState> = mutable.asStateFlow()

    init {
        viewModelScope.launch {
            val saved = withContext(Dispatchers.IO) { friday.link.client() }
            client = saved
            val address = friday.link.address?.toString().orEmpty()
            mutable.update { it.copy(linked = saved != null, address = address) }
            if (saved != null) {
                CheckWorker.start(friday)
                refresh()
            }
        }
    }

    /** Saves the connection only after Core accepted it. */
    fun connect(addressText: String, tokenText: String) {
        val address = ServerAddress.parse(addressText)
        val token = Token.parse(tokenText)
        if (address == null || token == null) {
            val error = if (address == null) SetupError.ADDRESS else SetupError.TOKEN
            mutable.update { it.copy(setupError = error, problem = null) }
            return
        }
        if (state.value.busy) return
        mutable.update { it.copy(busy = true, setupError = null, problem = null) }
        viewModelScope.launch {
            val candidate = friday.link.client(address, token)
            try {
                val now = withContext(Dispatchers.IO) { candidate.snapshot() }
                withContext(Dispatchers.IO) {
                    friday.link.save(address, token)
                    friday.link.seen = seenAfter(now)
                }
                client = candidate
                CheckWorker.start(friday)
                mutable.value = UiState(linked = true, address = address.toString(), snapshot = now)
            } catch (e: FridayException) {
                mutable.update { it.copy(busy = false, problem = e.problem) }
            } catch (_: GeneralSecurityException) {
                mutable.update { it.copy(busy = false, setupError = SetupError.KEYSTORE) }
            } catch (_: ProviderException) { // how the Keystore reports its own failures
                mutable.update { it.copy(busy = false, setupError = SetupError.KEYSTORE) }
            }
        }
    }

    /** Reads the list again. What is on the screen needs no notification any more. */
    suspend fun refresh() {
        val client = client ?: return
        try {
            val now = withContext(Dispatchers.IO) { client.snapshot() }
            if (this.client !== client) return // forgotten meanwhile
            friday.link.seen = seenAfter(now)
            friday.notifier.clearAnswered(now)
            mutable.update { it.copy(snapshot = now, problem = null) }
        } catch (e: FridayException) {
            if (this.client === client) mutable.update { it.copy(problem = e.problem) }
        }
    }

    fun ask(ask: Ask, decision: Decision) =
        mutable.update { it.copy(question = Question(ask, decision), answerProblem = null) }

    fun back() = mutable.update { if (it.busy) it else it.copy(question = null) }

    /** Sends the answer to the question on the screen, once. */
    fun confirm() {
        val question = state.value.question ?: return
        val client = client ?: return
        if (state.value.busy) return
        mutable.update { it.copy(busy = true) }
        viewModelScope.launch {
            val problem = try {
                withContext(Dispatchers.IO) { client.answer(question.ask, question.decision) }
                null
            } catch (e: FridayException) {
                e.problem
            }
            refresh()
            if (this@FridayModel.client === client) {
                mutable.update { it.copy(busy = false, question = null, answerProblem = problem) }
            }
        }
    }

    fun dismissAnswerProblem() = mutable.update { it.copy(answerProblem = null) }

    fun forget() {
        client = null
        CheckWorker.stop(friday)
        friday.notifier.clearAll()
        viewModelScope.launch {
            withContext(Dispatchers.IO) { friday.link.forget() }
            mutable.value = UiState(linked = false)
        }
    }
}
