import XCTest

/// Native navigation and detents: Mac-rendered tests cannot exercise these.
@MainActor final class ModelsUI: XCTestCase {
    private let entry = "Models, default provider and model for this factory, button"

    func testChangedStates() {
        for look in ["dark", "light", "ax3", "ax5"] {
            for state in ["normal", "failed", "uncertain", "degraded"] {
                let app = settings(look, state)
                keep("\(look)-settings")
                app.buttons[entry].tap()
                sleep(2)
                if look == "ax5", state != "degraded" {
                    XCTAssertGreaterThan(app.buttons["Provider, Codex, choose provider"].frame.height, 100)
                }
                keep("\(look)-\(state)-top")
                if state == "failed" || state == "uncertain" {
                    app.buttons["Provider, Codex, choose provider"].tap()
                    app.buttons["Claude Code"].tap()
                    reveal(app.buttons["Save"], in: app)
                    app.buttons["Save"].tap()
                    reveal(app.buttons["Reload setting"], in: app)
                    XCTAssertFalse(app.buttons["Save"].isEnabled)
                    keep("\(look)-\(state)-outcome")
                    app.swipeDown(); app.swipeDown()
                    keep("\(look)-\(state)-retained-draft")
                    for page in 1...4 {
                        app.swipeUp()
                        keep("\(look)-\(state)-page\(page)")
                    }
                } else if state == "degraded" {
                    XCTAssertTrue(app.staticTexts["Invalid bot configuration"].exists)
                    XCTAssertFalse(app.staticTexts["Connect to save."].exists)
                    reveal(app.buttons["Save"], in: app)
                    XCTAssertFalse(app.buttons["Save"].isEnabled)
                    keep("\(look)-degraded-bottom")
                } else {
                    reveal(app.buttons["Save"], in: app)
                    keep("\(look)-normal-bottom")
                }
                app.terminate()
            }
        }
    }

    func testSharedSheetBackAndSave() {
        for look in ["dark", "ax5"] {
            let app = settings(look, "normal")
            let before = app.navigationBars["Settings"].frame.minY
            keep("\(look)-shared-settings-before")
            app.buttons[entry].tap()
            XCTAssertTrue(app.buttons["Provider, Codex, choose provider"].waitForExistence(timeout: 5))
            sleep(1)
            keep("\(look)-shared-models")
            app.navigationBars.buttons.element(boundBy: 0).tap()
            XCTAssertTrue(app.buttons[entry].waitForExistence(timeout: 5))
            sleep(2)
            XCTAssertEqual(app.navigationBars["Settings"].frame.minY, before, accuracy: 2)
            keep("\(look)-shared-settings-after")
            app.buttons[entry].tap()
            app.buttons["Provider, Codex, choose provider"].tap()
            app.buttons["Claude Code"].tap()
            app.buttons["Model, opus, choose model"].tap()
            app.buttons["sonnet"].tap()
            reveal(app.buttons["Save"], in: app)
            app.buttons["Save"].tap()
            XCTAssertTrue(app.buttons[entry].waitForExistence(timeout: 5))
            sleep(2)
            XCTAssertEqual(app.navigationBars["Settings"].frame.minY, before, accuracy: 2)
            keep("\(look)-shared-saved")
            app.terminate()
        }
    }

    func testProjectAboutSharedSheet() {
        for look in ["dark", "ax5"] {
            let app = launch(look, "normal")
            let projects = app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'Projects'")).firstMatch
            XCTAssertTrue(projects.waitForExistence(timeout: 10))
            projects.tap()
            let checkout = app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'checkout'")).firstMatch
            XCTAssertTrue(checkout.waitForExistence(timeout: 5))
            checkout.tap()
            let about = app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'About.'")).firstMatch
            for _ in 0..<12 where !about.isHittable { app.swipeUp() }
            XCTAssertTrue(about.isHittable)
            about.tap()
            XCTAssertTrue(app.buttons["Close"].waitForExistence(timeout: 5))
            sleep(2)
            keep("\(look)-about-top")
            app.swipeUp(); keep("\(look)-about-bottom")
            app.buttons["Close"].tap()
            XCTAssertTrue(about.waitForExistence(timeout: 5))
            app.terminate()
        }
    }

    private func launch(_ look: String, _ state: String) -> XCUIApplication {
        let app = XCUIApplication()
        app.launchEnvironment = ["STATE": state, "LOOK": look]
        if look.hasPrefix("ax") {
            // Presented sheets take the native category, not just the root
            // view's DynamicTypeSize override.
            app.launchArguments = ["-UIPreferredContentSizeCategoryName",
                look == "ax3" ? "UICTContentSizeCategoryAccessibilityXL" : "UICTContentSizeCategoryAccessibilityXXXL"]
        }
        app.launch()
        return app
    }

    private func settings(_ look: String, _ state: String) -> XCUIApplication {
        let app = launch(look, state)
        let factory = app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'Factory acme'")).firstMatch
        XCTAssertTrue(factory.waitForExistence(timeout: 10))
        factory.tap()
        let settings = app.buttons["Settings"]
        for _ in 0..<12 where !settings.isHittable { app.swipeUp() }
        XCTAssertTrue(settings.isHittable)
        settings.tap()
        XCTAssertTrue(app.buttons[entry].waitForExistence(timeout: 5))
        sleep(1)
        return app
    }

    private func reveal(_ button: XCUIElement, in app: XCUIApplication) {
        for _ in 0..<8 where !button.isHittable { app.swipeUp() }
        XCTAssertTrue(button.isHittable)
    }

    private func keep(_ name: String) {
        let shot = XCUIScreen.main.screenshot()
        let attachment = XCTAttachment(screenshot: shot)
        attachment.name = name
        attachment.lifetime = .keepAlways
        add(attachment)
    }
}
