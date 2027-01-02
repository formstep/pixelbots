import ForgeDemo
import ForgeText
import ForgeWire
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

@MainActor @Suite(.serialized) struct QuestionHeadTests {
    @Test func onlyEnabledButtonsHaveHoverGrounds() async throws {
        let demo = try await Demo()
        let queue = Questions()
        queue.update([.run(1), .run(2)], isWriting: false)
        let stage = try await Stage(
            QuestionControls(queue: queue)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(Paint.panel)
                .environment(\.isDesk, true)
                .environment(\.isAllPointedAt, true),
            of: demo.session, Setting(name: "hover", screen: CGSize(width: 360, height: 100), foot: 0, head: 0))
        let heard = try await stage.heard()
        let image = try stage.picture()
        try image.keep("question-controls-hover")
        func ground(_ label: String) throws -> UInt32 {
            let frame = try #require(heard.first { $0.label == label }).frame
            return try #require(image.pixels(CGRect(x: frame.midX, y: 36, width: 1, height: 1)).first)
        }
        let panel = try #require(image.pixels(CGRect(x: 8, y: 36, width: 1, height: 1)).first)
        #expect(try ground("Previous question") == panel)
        #expect(try ground("1 of 2") == panel)
        #expect(try ground("Next question") != panel)
        #expect(try ground("Later") != panel)
    }

    @Test(arguments: [false, true])
    func aSingleInterruptedQuestionKeepsLaterInItsHead(_ desk: Bool) async throws {
        let demo = try await Demo(link: RequestTrailLink())
        var run = try #require(demo.store.runs.value?.first)
        run.standing = .known(.interrupted)
        let left = try #require(LeftRun(run, demo.store.leader))
        let queue = Questions()
        queue.update([.run(run.number)], isWriting: false)
        let stage = try await Stage(
            Group {
                if desk { DeskLeftRun(left: left, store: demo.store, seen: demo.seen(), isInPrompt: true) }
                else { PhoneLeftWork(left: left, store: demo.store, seen: demo.seen()) }
            }.environment(\.promptQuestionQueue, queue), of: demo.session)
        let heard = try await stage.heard()
        let head = try #require(heard.first { $0.label == left.head })
        let later = try #require(heard.first { $0.label == "Later" })
        #expect(later.frame.minY <= head.frame.maxY && later.frame.maxY >= head.frame.minY)
        #expect(later.frame.minX >= head.frame.maxX)
        #expect(later.frame.width >= Space.tap && later.frame.height >= Space.tap)
        #expect(!heard.contains { $0.label == "Previous question" || $0.label == "Next question" })
    }

    @Test(arguments: [402.0, 760.0, 1180.0], [ColorScheme.dark, .light])
    func controlsShareTheHeadAndReserveTheirOwnWidth(_ width: Double, _ scheme: ColorScheme) async throws {
        let ask = """
        {"kind":"question","about":"the original request with a long name","question":"Which approach should we use?","choices":["First","Second"]}
        """
        let asks = (1...3).map { id in
            """
            {"id":\(id),"requested_by":"backend-developer","created_at_ms":\(id),"ask":\(ask)}
            """
        }.joined(separator: ",")
        let demo = try await Demo(link: QuestionLink("[\(asks)]"))
        let at = Whereabouts()
        let queue = at.questions(in: demo.store)
        let desk = width != 402
        let setting = Setting(name: "head", scheme: scheme,
                              screen: CGSize(width: width, height: desk ? 900 : 874),
                              foot: desk ? 0 : 34, head: desk ? 0 : Stage.statusBar)
        let stage = try await Stage(
            ChatScreen(session: demo.session, store: demo.store, talk: .lead)
                .environment(\.isDesk, desk).environment(\.device, desk ? .here : .phone),
            of: demo.session, setting, at)
        try await stage.settle()
        let next = try #require(try await stage.heard().first { $0.label == "Next question" })
        next.press()
        try await stage.settle()
        #expect(queue.index == 1)
        let heard = try await stage.heard()
        let head = try #require(heard.first { $0.role == "AXHeading" && $0.label.contains("asks") })
        let later = try #require(heard.first { $0.role == "AXButton" && $0.label == "Later" })
        let controls = heard.filter { ["Previous question", "Next question", "Later", "2 of 3"].contains($0.label) }
        #expect(controls.count >= 4)
        for control in controls {
            if desk {
                #expect(abs(control.frame.minY - head.frame.minY) < Space.tap)
                #expect(control.frame.minX >= head.frame.maxX - Space.hair)
            } else {
                #expect(control.frame.maxY <= head.frame.minY + Space.hair)
                #expect(control.frame.minY >= later.frame.minY - Space.hair)
                #expect(head.frame.minY - later.frame.maxY <= Space.s + Space.hair)
            }
            if control.role == "AXButton" {
                #expect(control.frame.width >= Space.tap && control.frame.height >= Space.tap)
            }
        }
        #expect(later.frame.maxX <= width - Space.l)
        try stage.picture().keep("348-question-long-\(Int(width))-\(scheme)")
        later.press()
        #expect(queue.shown == nil)
    }
}
