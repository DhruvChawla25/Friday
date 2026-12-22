// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation
import Testing

@testable import Friday

struct UITestHookTests {
    @Test func needsItsOwnLaunchArgument() {
        #expect(!UITestHook.isActive(arguments: ["Friday"]))
        #expect(!UITestHook.isActive(arguments: ["Friday", "-NSDocumentRevisionsDebugMode", "YES"]))
        #expect(UITestHook.isActive(arguments: ["Friday", "-FridayUITestDashboard"]))
    }

    @Test func memoryIsNewDisabledAndOutsideTheRealFile() {
        let first = UITestHook.throwawayMemory()
        #expect(!first.isEnabled)
        #expect(first.facts().isEmpty)
        #expect(first.fileURL != MemoryStore.standard.fileURL)
        #expect(first.fileURL.path.hasPrefix(FileManager.default.temporaryDirectory.path))
        #expect(first.fileURL != UITestHook.throwawayMemory().fileURL)
    }
}
