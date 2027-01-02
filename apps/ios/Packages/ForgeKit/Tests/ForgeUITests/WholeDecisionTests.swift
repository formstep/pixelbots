import AskSamples
import ForgeDemo
import ForgeText
import ForgeWire
import Foundation
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

@MainActor @Suite(.serialized) struct WholeDecisionUI {
    private func list(_ ask: String) -> String {
        "[{\"id\":3,\"requested_by\":\"qa\",\"channel\":\"#85\",\"ask\":\(ask),\"created_at_ms\":95460000}]"
    }

    private func stage(_ ask: String, desk: Bool = true, scheme: ColorScheme = .dark) async throws
        -> (Stage, Demo, QuestionLink)
    {
        let link = QuestionLink(list(ask))
        let demo = try await Demo(link: link)
        let info = try #require(demo.store.asks.value?.first)
        let stage = try await Stage(
            QuestionAsk(info: info, store: demo.store, seen: demo.seen(), room: 600)
                .environment(\.isDesk, desk).environment(\.device, desk ? .here : .phone),
            of: demo.session, Setting.dark.with { $0.scheme = scheme })
        try await Task.sleep(for: Desk.rest * 2)
        try await stage.settle()
        return (stage, demo, link)
    }

    @Test(arguments: ["brief", "skill_change", "term", "decision", "file", "trust", "mcp_tools"])
    func incompleteOrUnavailableMaterialNeverOffersAcceptance(_ kind: String) async throws {
        var ask = try #require(Asks.all[kind]?.first)
        if kind == "file" { ask = try #require(Asks.all[kind]?.last) }
        if kind == "trust" { ask = ask.replacing(#""more": 0"#, with: #""more": 2"#) }
        if kind == "mcp_tools" { ask = ask.replacing(#""schema": "{}", "#, with: "") }
        let (stage, _, link) = try await stage(ask)
        try await stage.scroll()
        let heard = try await stage.heard()
        #expect(heard.contains { $0.label.contains("Approval is unavailable") })
        #expect(!heard.contains { $0.role == "AXButton" && ["Accept it", "Trust the change", "Offer them to bots", "Allow once", "Edit it first", "More"].contains($0.label) })
        #expect(link.answers.isEmpty)
    }

    @Test(arguments: [true, false])
    func scopePrecedesAnswersAndOnlyThePhoneShowsTheRequestTime(_ desk: Bool) async throws {
        let ask = try #require(Asks.all["read_code"]?.first)
        let (stage, _, _) = try await stage(ask, desk: desk)
        let heard = try await stage.heard()
        let scope = try #require(heard.first { $0.label.contains("A yes covers the code of later projects too") })
        if desk {
            let yes = try #require(heard.first { $0.label == "Yes" })
            #expect(scope.frame.maxY <= yes.frame.minY)
            #expect(!heard.contains { $0.label.hasPrefix("asked,") })
        } else {
            let details = try #require(heard.first { $0.label.hasPrefix("Asked ") })
            let onMac = try #require(heard.first { $0.label.contains("Answer this on your Mac") })
            #expect(scope.frame.maxY <= onMac.frame.minY && onMac.frame.maxY <= details.frame.minY)
        }
    }

    @Test func aCompleteToolDefinitionIsShownBeforeItsAnswer() async throws {
        let ask = try #require(Asks.all["mcp_tools"]?.first)
        let (stage, _, _) = try await stage(ask)
        try await stage.scroll()
        let heard = try await stage.heard()
        let schema = try #require(heard.first { $0.label == "{}" })
        let yes = try #require(heard.first { $0.label == "Offer them to bots" })
        #expect(schema.frame.maxY <= yes.frame.minY)
        #expect(yes.isOn)
    }

    @Test(.enabled(if: ProcessInfo.processInfo.environment["FORGE_SHOTS"] != nil),
          arguments: [760, 1_180, 402], [ColorScheme.dark, .light])
    func scopeAndMissingMaterialPictures(_ width: Int, _ scheme: ColorScheme) async throws {
        for kind in ["read_code", "brief", "mcp_tools"] {
            let ask = try #require(Asks.all[kind]?.first)
            let link = QuestionLink(list(ask))
            let demo = try await Demo(link: link)
            let desk = width != 402
            let setting = Setting(name: "decision", scheme: scheme,
                screen: CGSize(width: width, height: desk ? 780 : 874), foot: desk ? 0 : 34, head: desk ? 0 : Stage.statusBar)
            let stage: Stage
            if desk {
                stage = try await Stage(DeskView(session: demo.session, opening: "waiting:3"), of: demo.session, setting)
                try await Task.sleep(for: .milliseconds(700))
            } else {
                stage = try await Stage(ChatScreen(session: demo.session, store: demo.store, talk: .lead)
                    .environment(\.device, .phone), of: demo.session, setting)
            }
            try await Task.sleep(for: Desk.rest * 2)
            try await stage.settle()
            let prefix = "decision-\(width)-\(scheme)-\(kind)"
            try stage.picture().keep("\(prefix)-top")
            try await stage.scroll(widerThan: desk ? Desk.sidebar.most : 0, listAt: 1)
            try stage.picture().keep("\(prefix)-end")
        }
    }

    @Test(.enabled(if: ProcessInfo.processInfo.environment["FORGE_SHOTS"] != nil),
          arguments: [760, 1_180, 402], [ColorScheme.dark, .light])
    func wholeScrollingRoute(_ width: Int, _ scheme: ColorScheme) async throws {
        let question = (1...14).map { "Question paragraph \($0): read this whole before choosing what happens next." }.joined(separator: "\n\n") + "\nQUESTION ENDS HERE"
        let ask = try Asks.text(["kind": "question", "about": "the complete decision", "question": question,
            "choices": ["First complete choice: " + String(repeating: "words ", count: 40), "Second complete choice"]])
        let link = QuestionLink(list(ask))
        let demo = try await Demo(link: link)
        let desk = width != 402
        let setting = Setting(name: "decision", scheme: scheme,
            screen: CGSize(width: width, height: desk ? 780 : 874), foot: desk ? 0 : 34, head: desk ? 0 : Stage.statusBar)
        let stage: Stage
        if desk {
            stage = try await Stage(DeskView(session: demo.session, opening: "waiting:3"), of: demo.session, setting)
            try await Task.sleep(for: .milliseconds(700))
        } else {
            stage = try await Stage(ChatScreen(session: demo.session, store: demo.store, talk: .lead)
                .environment(\.device, .phone), of: demo.session, setting)
        }
        try await Task.sleep(for: Desk.rest * 2)
        try await stage.settle()
        let prefix = "decision-\(width)-\(scheme)"
        try stage.picture().keep("\(prefix)-00-top")
        for step in 1...12 {
            let moved = try await stage.scroll(by: 220, widerThan: desk ? Desk.sidebar.most : 0, listAt: 1)
            try stage.picture().keep("\(prefix)-\(String(format: "%02d", step))-route")
            if moved < 1 { break }
        }
        let heard = try await stage.heard()
        let end = try #require(heard.first { $0.label.contains("QUESTION ENDS HERE") })
        let first = try #require(heard.first { $0.role == "AXButton" && $0.label.contains("First complete choice") })
        #expect(end.frame.maxY <= first.frame.minY)
        if desk {
            #expect(!heard.contains { $0.label.hasPrefix("asked,") })
        } else {
            let details = try #require(heard.first { $0.label.hasPrefix("Asked ") })
            #expect(first.frame.maxY <= details.frame.minY)
        }
    }
}
