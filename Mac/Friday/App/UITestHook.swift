// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

#if DEBUG
    import Foundation

    /// Lets FridayUITests open the dashboard without the orb or the shortcut.
    /// Compiled into Debug builds only, and does nothing without the launch
    /// argument. With it, Friday opens just the dashboard: no orb, shortcut,
    /// talk key, WhatsApp, calendar or Core, and an empty memory file.
    enum UITestHook {
        static let argument = "-FridayUITestDashboard"

        static func isActive(arguments: [String] = ProcessInfo.processInfo.arguments) -> Bool {
            arguments.contains(argument)
        }

        /// A new, disabled memory in the temporary folder, so a test never
        /// reads or changes what you asked Friday to remember.
        static func throwawayMemory() -> MemoryStore {
            let id = "FridayUITest-\(UUID().uuidString)"
            return MemoryStore(
                fileURL: FileManager.default.temporaryDirectory.appending(path: "\(id)/memory.txt"),
                defaultsSuite: id)
        }
    }
#endif
