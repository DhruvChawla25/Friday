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
        if let asked = AgentPromptSkill.parse(Command(request).core), asked.prompt.isEmpty {
            return .prompt(agent: asked.agent.displayName)
        }
        return nil
    }

    /// Nil when these words are a new command, not an answer.
    /// - Parameter earlier: what you said before Friday's question came up.
    func answer(_ text: String, earlier: String?, isCommand: (Command) -> Bool) -> Answer? {
        let said = Command(text)
        let no =
            /(?:no|nope|nah|not now|never ?mind|cancel|nothing|(?:forget|leave) it|don't)(?:[\s,.!]+(?:no|thanks|thank you|please|friday|not now|never ?mind|cancel|that|(?:forget|leave) it|don't|do (?:it|that)))*/
        if said.normalized.wholeMatch(of: no) != nil { return .say(String(localized: "All right.")) }
        if case .offer(let request) = self {
            let yes =
                /(?:yes|yeah|yep|yup|sure|ok|okay|alright|please|absolutely|definitely|of course|go ahead|go for it|sounds good|why not|do (?:it|that|so)|you can|ask (?:it|him|her|them|claude))(?:[\s,.!]+(?:yes|yeah|sure|ok|okay|please|of course|go ahead|go for it|do|do (?:it|that|so)|you can|ask (?:it|him|her|them|claude)|friday|thanks|thank you))*/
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

    /// "Ask Claude the last thing I asked", with that thing in its place.
    static func filledIn(_ request: String, earlier: String?) -> String {
        let said = Command(request).core
        guard let earlier, let asked = AgentPromptSkill.parse(said), pointsBack(Command(asked.prompt)),
            said.raw.hasSuffix(asked.prompt)
        else { return request }
        return said.raw.dropLast(asked.prompt.count) + earlier
    }

    /// "The question I had just asked you before", "what I just said".
    private static func pointsBack(_ said: Command) -> Bool {
        let thing = "(?:the|that|my)(?: very)?(?: same| last| previous)? (?:question|thing|request)"
        let asked = " i(?: had| was)?(?: just)? (?:asked|asking|said|saying)(?: you)?(?: about)?"
        let before = "(?: before| earlier| just now| a (?:minute|moment|second) ago)?"
        return said.core.normalized.matches(
            "^(?:about )?(?:that|the same|the (?:last|previous) one|\(thing)(?:(?: from| as)? (?:before|earlier))?"
                + "|(?:\(thing)(?: that)?|what(?:ever)?)\(asked)\(before))$")
    }
}
