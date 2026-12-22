// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Testing

@testable import Friday

struct SpokenNamesTests {
    @Test(arguments: [
        ("Open clot code in terminal.", "Open Claude Code in terminal."),
        ("open cloud code", "open Claude Code"),
        ("Ask cloud to check it", "Ask Claude to check it"),
        ("ask Cloud.", "ask Claude."),
        ("ask clot code to check it", "ask Claude Code to check it"),
        ("Can you tell clot about the bug?", "Can you tell Claude about the bug?"),
        ("Open Cloud.", "Open Claude."),
        ("Open, open code.", "Open OpenCode."),
        ("Open code in terminal.", "Open OpenCode in terminal."),
        ("It is a model on the laptop. Use it via open code.", "It is a model on the laptop. Use it via OpenCode."),
        ("Leave Quinn, open open code", "Leave Quinn, open OpenCode"),
        ("Run a llama", "Run Ollama"),
        ("open a llama in the terminal", "open Ollama in the terminal"),
        ("Which a llama models do I have?", "Which Ollama models do I have?"),
        ("ask Quinn to fix it with Quinn code", "ask Quinn to fix it with Qwen Code"),
        ("use the local models like Quinn", "use the local models like Qwen"),
        ("run the Quinn model", "run the Qwen model"),
        ("run Quinn in open code", "run Qwen in OpenCode"),
        ("Connect my real me watch", "Connect my Realme Watch"),
        ("connect the real me watch and open clot code", "connect the Realme Watch and open Claude Code"),
    ])
    func putsNamesRight(heard: String, meant: String) {
        #expect(SpokenNames.corrected(heard) == meant)
        #expect(SpokenNames.corrected(meant) == meant)
    }

    @Test(arguments: [
        "the cloud is dark", "Is my cloud storage full?", "ask the cloud team", "ask cloud support to call me",
        "open cloud settings", "open iCloud", "deploy the cloud code", "a blood clot", "tell me about cloud computing",
        "Quinn called me", "ask Quinn to call", "open Quinn's letter", "is Quinn model material",
        "fashion models like Gwen", "a llama is an animal", "I saw a llama run", "I run a llama farm",
        "make a llama model of clay", "a photo with a llama", "the source is open code",
        "open code review", "we use open code reviews", "this is the real me", "let the real me watch",
        "the real me watches films", "What time is it?", "",
    ])
    func leavesOrdinarySentencesAlone(sentence: String) {
        #expect(SpokenNames.corrected(sentence) == sentence)
    }
}
