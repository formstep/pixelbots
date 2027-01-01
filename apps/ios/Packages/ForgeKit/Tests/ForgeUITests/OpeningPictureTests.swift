import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

@MainActor @Suite(.serialized)
struct OpeningPictures {
    /// A paragraph can't be cut into rows. One as long as a chat shows is
    /// about 11,500 points high in your bubble on the narrowest phone, and
    /// at these places SwiftUI's guess of the chat's end was that far off.
    @Test(arguments: [76, 78, 86])
    func aChatWithAVeryLongParagraphOpensAtItsEnd(_ seq: Int) async throws {
        let link = HistoryLink(total: 100, yours: [seq], unbroken: (seq, 11_900))
        let demo = try await Demo(link: link)
        let whereabouts = Whereabouts()
        whereabouts.questions(in: demo.store).later()
        let stage = try await Stage(
            FirstScreen(session: demo.session, tab: .chats),
            of: demo.session, .dark, whereabouts)
        // The first time, SwiftUI has been seen to tell of only some of it.
        _ = try await stage.heard()
        let newest = try #require(try await stage.heard().first { $0.label == "Message 100." })
        let prompt = try #require(try await stage.heard().first { $0.role == "AXTextField" })
        #expect(newest.frame.minY > Stage.bar && newest.frame.maxY < prompt.frame.minY, "\(newest.frame)")
        let middle = CGRect(x: 0, y: 200, width: 402, height: 300)
        #expect(try !stage.picture().isOnly(.canvas, in: middle))
    }
}
