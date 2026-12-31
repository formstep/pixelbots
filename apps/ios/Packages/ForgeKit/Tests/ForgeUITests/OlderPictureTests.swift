import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

/// What you read stays where it is when older messages come in over it.
@MainActor @Suite(.serialized)
struct OlderPictures {
    struct Case: CustomTestStringConvertible {
        var total = 600
        var pages = 1
        var up: CGFloat = 300
        var isMixed = false
        var isNarrow = false
        /// How many come in.
        var older: Int { min(total - 50, pages * 50) }
        var testDescription: String {
            "\(older) of \(total) in \(pages), \(up) up\(isMixed ? ", mixed" : "")\(isNarrow ? ", 375" : "")"
        }
    }

    @Test(arguments: [
        Case(total: 82), Case(total: 100), Case(total: 130), Case(), Case(pages: 5), Case(up: 700),
        Case(isMixed: true), Case(pages: 3, isMixed: true), Case(up: 1_200, isMixed: true),
        Case(isMixed: true, isNarrow: true), Case(pages: 3, up: 500, isNarrow: true),
    ])
    func olderMessagesLeaveWhatYouReadInItsPlace(_ given: Case) async throws {
        let demo = try await Demo(
            link: HistoryLink(total: given.total, yours: [], isMixed: given.isMixed))
        let stage = try await stage(demo.session, given.isNarrow ? .narrow : .dark)
        try await stage.scrollUp(by: given.up)
        let chat = demo.store.chat(.lead)
        try #require(chat.messages.count == 50, "none came by itself")
        // Those out of view aren't kept up to date.
        let browsing = try await stage.heard()
        let foot = try #require(browsing.first { $0.label == "To the newest message" }).frame.minY
        let before = browsing.filter {
            ($0.label.hasPrefix("Message ") || $0.label.hasPrefix("Words "))
                && $0.frame.minY > Stage.bar && $0.frame.maxY < foot
        }
        try #require(!before.isEmpty)
        for page in 1...given.pages {
            _ = await demo.store.readOlder(in: .lead, once: {})
            try await stage.settle()
            #expect(chat.messages.count == min(given.total, 50 + page * 50))
            let after = try await stage.heard()
            let moved = before.compactMap { read -> String? in
                guard let stayed = after.first(where: { $0.label == read.label }) else {
                    return "\(read.label) is gone"
                }
                let off = stayed.frame.minY - read.frame.minY
                return abs(off) < 1 ? nil : "\(read.label) moved by \(off)"
            }
            #expect(moved.isEmpty, "page \(page)")
        }
        #expect(chat.messages.count == 50 + given.older)
        #expect(try await stage.heard().contains { $0.label == "To your previous message" } == chat.hasOlder)
    }

    /// SwiftUI doesn't hold the place under a finger.
    @Test func olderMessagesComeOnceTheFingerIsLifted() async throws {
        let link = HistoryLink(total: 600, yours: [])
        let demo = try await Demo(link: link)
        let stage = try await stage(demo.session)
        let chat = demo.store.chat(.lead)
        for _ in 0..<4 { try await stage.scrollUp(by: 600) }
        try #require(link.older.isEmpty)
        var before: [Stage.Heard] = []
        // To within a screen of the first line, and not to it. How high the
        // rows above are is guessed until they're drawn, so it's measured.
        try await stage.scrollUp(by: try stage.scrolled() - 200) {
            try await stage.settle()
            #expect(link.older.count == 1)
            before = try await stage.heard().filter {
                $0.label.hasPrefix("Message ") && (Stage.bar + 60...600).contains($0.frame.minY)
            }
            #expect(chat.messages.count == 50)
        }
        // A second page is asked for before the first is laid out.
        try await until { chat.messages.count > 50 && !chat.isReadingOlder }
        #expect(chat.messages.count == 50 + link.older.count * 50)
        let after = try await stage.heard()
        try #require(!before.isEmpty)
        for read in before {
            let stayed = try #require(after.first { $0.label == read.label })
            #expect(abs(stayed.frame.minY - read.frame.minY) < 1, "\(read.label)")
        }
    }

    private func stage(_ session: Session, _ setting: Setting = .dark) async throws -> Stage {
        let whereabouts = Whereabouts()
        whereabouts.tap(.chats)
        return try await Stage(
            PushedScreen(session: session, place: .factorysChat, tab: .chats), of: session,
            setting, whereabouts, at: .factorysChat)
    }
}
