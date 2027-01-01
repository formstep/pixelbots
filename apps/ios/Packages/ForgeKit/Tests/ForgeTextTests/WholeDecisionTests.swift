import AskSamples
import Foundation
import Testing

@testable import ForgeText
@testable import ForgeWire

@Suite struct WholeDecisionTests {
    private func info(_ kind: String) throws -> ApprovalInfo {
        try Asks.info(#require(Asks.all[kind]?.first).replacing(#""more": 2"#, with: #""more": 0"#))
    }

    @Test(arguments: ["file", "edit", "trust", "skill_change", "brief", "term", "decision"])
    func onlyACompleteChangeOffersApproval(_ kind: String) throws {
        var whole = try info(kind)
        #expect(Answering(whole).yes != nil)
        #expect(whole.approvalRefusal == nil)
        switch whole.ask {
        case .permission(var permission):
            switch permission.target {
            case .file(var file): file.write?.more = 2; permission.target = .file(file)
            case .edit(var edit): edit.description?.more = 2; permission.target = .edit(edit)
            default: Issue.record("Not a change")
            }
            whole.ask = .permission(permission)
        case .trust(var trust): trust.more = 2; whole.ask = .trust(trust)
        case .text(var text): text.more = 2; whole.ask = .text(text)
        default: Issue.record("Not a change")
        }
        let refused = Answering(whole)
        #expect(refused.yes == nil && refused.keeps == nil && refused.edits == nil)
        #expect(refused.no != nil)
        #expect(whole.approvalRefusal?.contains("2 more changed lines") == true)
    }

    @Test(arguments: ["file", "edit", "trust", "skill_change", "brief", "term", "decision"])
    func missingChangeNeverCountsAsReadingIt(_ kind: String) throws {
        var missing = try info(kind)
        switch missing.ask {
        case .permission(var permission):
            switch permission.target {
            case .file(var file): file.write = nil; permission.target = .file(file)
            case .edit(var edit): edit.description?.diff = []; permission.target = .edit(edit)
            default: Issue.record("Not a change")
            }
            missing.ask = .permission(permission)
        case .trust(var trust): trust.diff = nil; missing.ask = .trust(trust)
        case .text(var text): text.diff = []; missing.ask = .text(text)
        default: Issue.record("Not a change")
        }
        #expect(missing.approvalRefusal != nil)
        #expect(Answering(missing).yes == nil && Answering(missing).edits == nil)
    }

    @Test(arguments: [nil, "", "{\"properties\":{\"to\":{\"type\":\"string\"}}}"] as [String?])
    func toolDefinitionsAreRequiredNotAPlaceholder(_ schema: String?) throws {
        var asked = try info("mcp_tools")
        guard case .mcpTools(var tools) = asked.ask else { Issue.record("Not tools"); return }
        tools.tools[0].schema = schema
        asked.ask = .mcpTools(tools)
        let allowed = schema?.isEmpty == false
        #expect((Answering(asked).yes != nil) == allowed)
        #expect((asked.approvalRefusal == nil) == allowed)
        let page = AskPage(asked, AskPlace(), .unknown, Moment(Date(timeIntervalSince1970: 95_460), calendar: Calendar(identifier: .gregorian)))
        #expect(!page.notes.joined().contains("Your Mac shows them"))
        if let schema, !schema.isEmpty { #expect(page.box.contains(.exact(schema))) }
    }

    @Test func serverAloneDoesNotPretendItHasToolDefinitions() throws {
        var asked = try info("mcp_tools")
        guard case .mcpTools(var tools) = asked.ask else { Issue.record("Not tools"); return }
        tools.tools = []
        asked.ask = .mcpTools(tools)
        #expect(Answering(asked).yes == "Start it")
        tools.known = true
        asked.ask = .mcpTools(tools)
        #expect(Answering(asked).yes == nil)
    }

    @Test func futureProjectsScopeIsContentNotAnAnswerFooter() throws {
        let asked = try info("read_code")
        let page = AskPage(asked, AskPlace(), .unknown, Moment(Date(timeIntervalSince1970: 95_460), calendar: Calendar(identifier: .gregorian)))
        #expect(page.notes.contains { $0.contains("A yes covers the code of later projects too") })
        #expect(!Answering(asked).under.joined().contains("later projects"))
    }
}
