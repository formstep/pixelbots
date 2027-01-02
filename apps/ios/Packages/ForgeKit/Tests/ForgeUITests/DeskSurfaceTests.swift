#if os(macOS)
import ForgeLink
import ForgeWire
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

@MainActor @Suite(.serialized) struct DeskSurfaceTests {
    @Test(arguments: [1, 2], [ColorScheme.dark, .light])
    func outlinesSurviveTheDisplayScale(_ scale: Int, _ scheme: ColorScheme) throws {
        let decision = ChatDecision(id: 5, words: "You trusted the change.", time: "18:55") { _ in }
        let prompt = Color.clear.frame(height: 98).modifier(PromptGround(isPrompt: true))
        for (name, surface) in [("decision", AnyView(decision)), ("prompt", AnyView(prompt))] {
            let renderer = ImageRenderer(content: surface.frame(width: 681)
                .background(Paint.canvas)
                .environment(\.isDesk, true)
                .environment(\.displayScale, CGFloat(scale))
                .environment(\._accessibilityReduceTransparency, true)
                .environment(\.colorScheme, scheme))
            renderer.scale = CGFloat(scale)
            let drawn = try Drawn(#require(renderer.cgImage))
            try drawn.keep("desk-\(name)-\(scheme)-\(scale)x")
            let w = drawn.image.width, h = drawn.image.height
            let inset = 32 * scale
            // Check every pixel on all four straight runs, away from corners.
            let horizontal = (inset..<(w - inset)).flatMap { [$0, (h - 1) * w + $0] }
            let vertical = (inset..<(h - inset)).flatMap { [$0 * w, $0 * w + w - 1] }
            let border = (horizontal + vertical).map { drawn.pixels[$0] & 255 }
            let darkest = try #require(border.min())
            let lightest = try #require(border.max())
            #expect(scheme == .dark ? darkest > 70 : lightest < 220, "\(name) \(darkest)...\(lightest)")
        }
    }

    @Test func theLastVisibleLineAboveTheNewestButtonKeepsItsColor() throws {
        let renderer = ImageRenderer(content: Rectangle().fill(Paint.panel)
            .modifier(ChatEdges(scroll: ChatScroll(), previous: PreviousMessage(), showsNewest: true,
                                isReadable: true, head: .constant(0), toNewest: {}) { EmptyView() })
            .frame(width: 360, height: 300)
            .environment(\.isDesk, true)
            .environment(\.colorScheme, .dark))
        let drawn = try Drawn(#require(renderer.cgImage))
        let x = 20
        let column = (0..<drawn.image.height).map { drawn.pixels[$0 * drawn.image.width + x] }
        #expect(column.allSatisfy { $0 == Paint.panel.values.dark || $0 == Paint.canvas.values.dark })
    }

    @Test(arguments: [ColorScheme.dark, .light])
    func doneKeepsRoomInsideItsHoverAndSeparateCardLinks(_ scheme: ColorScheme) async throws {
        let demo = try await Demo()
        demo.store.show([.results])
        await demo.store.settled()
        var result = try #require(demo.store.shelf.results.value?.first)
        result.pictures = []
        result.words = "Built a playful page with a private preview. Browser checks remain pending."
        result.bot = "backend-developer"
        var short = result
        short.card += 1
        short.words = "Ready to preview."
        let setting = Setting(name: "done", scheme: scheme, screen: CGSize(width: 680, height: 300), foot: 0, head: 0)
        let location = Whereabouts()
        let stage = try await Stage(
            DeskProjectDone(store: demo.store, results: [result, short], moment: demo.session.moment)
                .padding(Space.l)
                .environment(\.isDesk, true)
                .environment(\.isAllPointedAt, true),
            of: demo.session, setting, location)
        let buttons = try await stage.heard().filter { $0.role == "AXButton" }
        let picture = try stage.picture()
        try picture.keep("done-padding-\(scheme)")
        let main = try #require(buttons.first { $0.label.contains(result.words) })
        let number = try #require(buttons.first { $0.label == "Open card #\(result.card)" })
        let frame = main.frame
        // Sample the straight edges, clear of the continuous rounded corners.
        let inside = frame.insetBy(dx: 2 * Desk.rowCorner, dy: 0)
        for y in [frame.minY, frame.maxY - Space.s] {
            let strip = CGRect(x: inside.minX, y: y, width: inside.width, height: Space.s)
            #expect(Set(picture.pixels(strip)).count == 1)
            #expect(!picture.isOnly(.canvas, in: strip, scheme))
        }
        main.press()
        #expect(location.open[location.tab]?.last == .card(result.card))
        number.press()
        #expect(location.open[location.tab]?.last == .originalCard(result.card))
    }

    private struct ProjectLink: DeskLink {
        let base: StagedLink
        var states: AsyncStream<LinkState> { base.states }
        var notes: AsyncStream<Note> { base.notes }
        func connect() { base.connect() }
        func close() { base.close() }
        func call(_ method: ForgeWire.Method, _ params: Data) async throws -> Data {
            try await base.call(method, params)
        }
        func call(_ method: DeskMethod, _ params: Data) async throws -> Data {
            guard method == .documentList || method == .fileList else { throw LinkError.noAnswer }
            return Data("[]".utf8)
        }
    }

    @Test func anEmptyProjectWaitsForResultsAndKeepsItsPrompt() async throws {
        let link = StagedLink(answers: [
            .boardShow: #"{"columns":[],"cards":[]}"#, .resultList: #"{"results":[],"total":0}"#
        ], held: [.resultList])
        let demo = try await Demo(link: ProjectLink(base: link))
        let stage = try await Stage(
            DeskProject(session: demo.session, store: demo.store, name: "shop").environment(\.isDesk, true),
            of: demo.session, Setting(name: "empty", screen: CGSize(width: 900, height: 680), foot: 0, head: 0))
        let words = "No cards yet"
        #expect(try await !stage.heard().contains { $0.label == words })
        link.release(.resultList)
        await demo.session.settled()
        try await stage.settle()
        let heard = try await stage.heard()
        try stage.picture().keep("desk-empty-project")
        #expect(heard.contains { $0.label == words })
        #expect(heard.contains { $0.label == "Describe the first task for this project in the message field below." })
        #expect(heard.contains { $0.label == "Write about shop" })
        link.refuse(.resultList, "Results are unavailable.")
        demo.store.retry([.projectResults("shop", before: nil)])
        await demo.session.settled()
        let failed = try await stage.heard()
        #expect(!failed.contains { $0.label == words })
        #expect(failed.contains { $0.label.contains("Results are unavailable") })
    }
}
#endif
