#if os(macOS)
import AppKit
import ForgeDemo
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

@MainActor @Suite(.serialized) struct DeskFactoryTests {
    @Test(arguments: [true, false])
    func nativeMenuIconsAndLocalKnowledge(_ local: Bool) async throws {
        let demo = try await (local ? Demo() : Demo(link: StagedLink()))
        var opened: DeskPlace?
        let stage = try await Stage(
            DeskFactory(session: demo.session)
                .environment(\.deskDestination, Handed { opened = $0 }),
            of: demo.session)
        let button = try #require(try await stage.heard().first { $0.role == "AXMenuButton" })
        let tracking = Tracking()
        let center = NotificationCenter.default
        center.addObserver(tracking, selector: #selector(Tracking.opened), name: NSMenu.didBeginTrackingNotification, object: nil)
        defer { center.removeObserver(tracking) }
        button.press()
        try await stage.settle()
        let menu = try #require(tracking.menu)
        let items = menu.items.filter { !$0.isSeparatorItem }
        #expect(items.contains { $0.title == "Settings" })
        #expect(items.contains { $0.title == "Used today" })
        #expect(items.allSatisfy { $0.image != nil }, "\(items.map(\.title))")
        #expect((menu.item(withTitle: "Knowledge") != nil) == local)
        if local {
            menu.performActionForItem(at: try #require(menu.items.firstIndex { $0.title == "Knowledge" }))
            #expect(opened == .knowledge)
        }
    }

    @MainActor private final class Tracking: NSObject {
        var menu: NSMenu?
        @objc func opened(_ note: Notification) {
            menu = note.object as? NSMenu
            menu?.cancelTracking()
        }
    }
}
#endif
