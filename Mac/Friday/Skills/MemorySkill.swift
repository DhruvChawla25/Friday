// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation

/// "remember …", "what do you remember", "forget everything".
struct MemorySkill: Skill {
    let name = "Memory"
    let example = "remember <fact>  ·  what do you remember  ·  forget everything"

    let memory: MemoryStore

    private static let listPhrases: Set<String> = [
        "what do you remember", "what do you remember about me", "show memory", "list memory", "memory",
        "do you have a memory",
    ]
    private static let wipePhrases: Set<String> = [
        "forget everything", "wipe memory", "clear memory",
    ]

    /// Without the fact itself, so Friday asks for it.
    private static let addPhrases: Set<String> = [
        "add to memory", "add to your memory", "add this to memory", "add something to memory", "save to memory",
    ]

    func canHandle(_ command: Command) -> Bool {
        // "Can you remember what I said" is a question, not a fact.
        command.normalized.matches("^remember\\b(?! (?:what|who|when|where|why|how)\\b)")
            || Self.addPhrases.contains(command.normalized)
            || Self.listPhrases.contains(command.normalized)
            || Self.wipePhrases.contains(command.normalized)
    }

    func handle(_ command: Command) async -> String {
        guard memory.isEnabled else { return Persona.memoryDisabled }

        if Self.wipePhrases.contains(command.normalized) {
            do { try memory.wipe() } catch { return Persona.memoryWriteFailed }
            return Persona.memoryWiped
        }
        if Self.listPhrases.contains(command.normalized) {
            let facts = memory.facts()
            guard !facts.isEmpty else { return Persona.memoryEmpty }
            return facts.map { "• \($0)" }.joined(separator: "\n")
        }
        guard let fact = command.argument(after: "remember that") ?? command.argument(after: "remember") else {
            return Persona.rememberWhat
        }
        do { try memory.append(fact) } catch { return Persona.memoryWriteFailed }
        return Persona.memorySaved
    }
}
