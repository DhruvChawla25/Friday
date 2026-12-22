// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation

/// A question Friday just asked, so that your next words can be the answer.
enum FollowUp: Equatable, Sendable {
    /// "What should I ask Claude?"
    case prompt(agent: String)
    /// "What should I remember?"
    case fact
    /// "Should I ask Claude?", about this request.
    case offer(String)

    enum Answer: Equatable, Sendable {
        /// Run this in place of the words you said.
        case run(String)
        case say(String)
    }

    /// After this long, your next words are a new command.
    static let lifetime: TimeInterval = 2 * 60

    /// The question in `reply`, if it is one.
    static func question(after request: String, reply: String) -> FollowUp? {
        if reply == Persona.rememberWhat { return .fact }
        if [Persona.offerToAskClaude, Persona.offerInsteadOfSearch].contains(reply) { return .offer(request) }
        if let asked = AgentPromptSkill.parse(Command(request)), asked.prompt.isEmpty {
            return .prompt(agent: asked.agent.displayName)
        }
        return nil
    }

    /// Nil when these words are a new command, not an answer.
    /// - Parameter earlier: what you said before Friday's question came up.
    func answer(_ text: String, earlier: String?, isCommand: (Command) -> Bool) -> Answer? {
        let said = Command(text)
        if ["no", "no thanks", "nope", "never mind", "nevermind", "cancel", "nothing", "forget it"]
            .contains(said.normalized)
        {
            return .say(String(localized: "All right."))
        }
        if case .offer(let request) = self {
            let yes = /(?:yes|yeah|yep|sure|ok|okay|please|go ahead|do it|do that|ask (?:it|claude)|[\s,])+/
            guard said.normalized.wholeMatch(of: yes) != nil else { return nil }
            return .run("ask Claude to \(request)")
        }
        guard !isCommand(said) else { return nil }
        if case .prompt(let agent) = self {
            let prompt = Self.pointsBack(said) ? earlier ?? said.raw : said.raw
            return .run("ask \(agent) to \(prompt)")
        }
        return .run("remember \(said.raw)")
    }

    /// "The question I had just asked you before", "what I just said".
    private static func pointsBack(_ said: Command) -> Bool {
        said.normalized.wholeMatch(
            of:
                /(?:about )?(?:(?:the|that|my) )?(?:same |last |previous )?(?:question|thing|request|what)(?: (?:that )?i (?:had )?(?:just )?(?:asked|said)(?: you)?(?: before| earlier| just now)?)?/
        ) != nil && said.words.count > 1
    }
}
