import AppKit
import ForgeText
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

/// What the list over the prompt was told to do, by keys.
@MainActor private final class Done {
    var filled: [Offer] = []
    var taken: [Offer] = []
    var closed = 0
}

@MainActor @Suite(.serialized)
struct DeskOffersTests {
    private func press(_ keys: [UInt16], shift: Bool = false, _ text: String) async throws -> Done {
        let demo = try await Demo(link: StagedLink(isWriting: false))
        let heard = Done()
        let offers = try #require(
            Offers(for: text, bots: ["developer", "designer", "qa"], projects: ["shop"], cards: demo.store.referenceCards))
        let list = DeskOffers(offers: offers, store: demo.store) {
            heard.filled.append($0)
        } take: {
            heard.taken.append($0)
        } close: {
            heard.closed += 1
        }
        let window = NSWindow(
            contentRect: CGRect(x: 0, y: 0, width: 700, height: 500), styleMask: [.titled],
            backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = NSHostingView(rootView: list.environment(\.isDesk, true))
        defer { window.contentView = nil }
        // It hears keys once it's drawn.
        try await Task.sleep(for: .milliseconds(400))
        for key in keys {
            // The list draws between two keys, as it does when you type.
            try await Task.sleep(for: .milliseconds(60))
            let event = try #require(
                NSEvent.keyEvent(
                    with: .keyDown, location: .zero, modifierFlags: shift ? .shift : [], timestamp: 0,
                    windowNumber: window.windowNumber, context: nil, characters: "",
                    charactersIgnoringModifiers: "", isARepeat: false, keyCode: key))
            NSApplication.shared.sendEvent(event)
        }
        return heard
    }

    private let up: UInt16 = 126
    private let down: UInt16 = 125
    private let tab: UInt16 = 48
    private let enter: UInt16 = 36
    private let escape: UInt16 = 53

    @Test func enterTakesTheOneThatsLitAndTabFillsItIn() async throws {
        #expect(try await press([enter], "/").taken == [.command(.newProject)])
        #expect(try await press([down, enter], "/").taken == [.command(.newBot)])
        #expect(try await press([down, down, tab], "@").filled == [.bot("qa")])
    }

    @Test func referencesTakeReturnAndTabWithoutChangingTheirMeaning() async throws {
        #expect(try await press([enter], "#").taken == [.reference(.project("shop"))])
        #expect(try await press([tab], "#83").filled == [.reference(.card(83))])
        #expect(try await press([enter], "#83").taken == [.reference(.card(83))])
    }

    @Test func itGoesAroundAtItsEnds() async throws {
        #expect(try await press([up, enter], "@").taken == [.bot("qa")])
        #expect(try await press([down, down, down, enter], "@").taken == [.bot("developer")])
    }

    @Test func escapeClosesItAndANewLineIsTheFields() async throws {
        #expect(try await press([escape], "/").closed == 1)
        #expect(try await press([enter], shift: true, "/").taken.isEmpty)
    }
}
