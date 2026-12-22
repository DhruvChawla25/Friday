// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import XCTest

/// Drives the real dashboard. This takes over the screen and keyboard, so it
/// is not part of `make test`: use `make uitest`, or let CI run it.
final class DashboardUITests: XCTestCase {
    override func setUp() {
        super.setUp()
        continueAfterFailure = false
    }

    @MainActor
    func testAskingTheTimeThenEscapeClosesTheDashboard() {
        let app = XCUIApplication()
        // The same argument as UITestHook, which only Debug builds have.
        app.launchArguments = ["-FridayUITestDashboard", "-ApplePersistenceIgnoreState", "YES"]
        app.launch()
        defer { app.terminate() }

        let field = app.textFields["dashboard.command"]
        XCTAssertTrue(field.waitForExistence(timeout: 30), "The dashboard did not open")

        field.click()
        field.typeText("what time is it\r")

        let reply = app.staticTexts["dashboard.latestReply"]
        XCTAssertTrue(reply.waitForExistence(timeout: 10), "No reply appeared")
        // macOS puts a text's words in its value; SwiftUI may use the label.
        let words = [reply.value as? String, reply.label].compactMap { $0 }
        XCTAssertTrue(words.contains { $0.hasPrefix("It is ") }, "Unexpected reply: \(words)")
        XCTAssertTrue(field.exists, "The dashboard closed by itself")

        app.typeKey(.escape, modifierFlags: [])
        XCTAssertTrue(field.waitForNonExistence(timeout: 5), "Esc did not close the dashboard")
    }
}
