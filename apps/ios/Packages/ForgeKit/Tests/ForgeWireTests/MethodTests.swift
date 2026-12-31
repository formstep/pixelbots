import Foundation
import Repository
import Testing

@testable import ForgeWire

/// What a phone may call, and every method forged has.
struct Methods {
    /// Those with a result in the fixtures: forge-proto's test holds them to
    /// its list, one for one (docs/spec-relay.md §5.4).
    var phones: Set<String>
    var forgeds: Set<String>

    init() throws {
        phones = Set(Fixture.all.filter { $0.folder == "result" }.map(\.of))
        let proto = try Repository.text("crates/forge-proto/src/methods.rs")
        forgeds = Set(proto.matches(of: /: &str = "([a-z_]+(?:\.[a-z_]+)+)"/).map { String($0.1) })
            .subtracting(["run.delta"])
    }

    /// The methods `source` names that a phone may not call.
    func refused(in source: String) -> [String] {
        let quoted = source.matches(of: /"([a-z_]+(?:\.[a-z_]+)+)"/).map { String($0.1) }
        return quoted.filter { forgeds.contains($0) && !phones.contains($0) }
    }
}

@Test func theListsAreReadWhole() throws {
    let methods = try Methods()
    #expect(methods.phones.isSuperset(of: ["session.hello", "approval.resolve", "usage.limits"]))
    #expect(methods.forgeds.isSuperset(of: methods.phones))
    #expect(methods.forgeds.count > 80)
}

@Test func everyMethodTheAppNamesIsOneAPhoneMayCall() throws {
    let methods = try Methods()
    for method in Method.allCases {
        #expect(methods.phones.contains(method.rawValue), "\(method)")
    }
    // The Mac app's own are in one file, which `theMacAppsOwnMethods` is for.
    let package = try Repository.swift(under: "apps/ios/Packages/ForgeKit/Sources")
        .filter { $0.path != "DeskMethod.swift" }
    let phone = try Repository.swift(under: "apps/ios/Packages/ForgePhone/Sources")
    let app = try Repository.swift(under: "apps/ios/App")
    #expect(package.contains { $0.path == "Method.swift" })
    #expect(phone.contains { $0.path == "RelayConnector.swift" })
    for file in package + phone + app {
        #expect(methods.refused(in: file.text) == [], "\(file.path)")
    }
}

/// What only the Mac app calls is refused to a phone by forged, and a phone's
/// link can't even ask: `RelayConnector` and the iPhone app name none of it.
@Test func theMacAppsOwnMethodsAreForgedsAndNoPhones() throws {
    let methods = try Methods()
    for method in DeskMethod.allCases {
        #expect(methods.forgeds.contains(method.rawValue), "\(method)")
        #expect(!methods.phones.contains(method.rawValue), "\(method) belongs in Method")
    }
    for file in try Repository.swift(under: "apps/ios/Packages/ForgePhone/Sources")
        + Repository.swift(under: "apps/ios/App")
    {
        #expect(!file.text.contains("DeskLink"), "\(file.path)")
        #expect(!file.text.contains("DeskMethod"), "\(file.path)")
        #expect(!file.text.contains("DeskAnswerParams"), "\(file.path)")
    }
}

@Test func aMethodAPhoneMayNotCallIsFound() throws {
    let methods = try Methods()
    let source = #"case move = "card.move"; let a = "project.list"; let b = "factory.loaded""#
    #expect(methods.refused(in: source) == ["card.move"])
    #expect(methods.refused(in: #""phone.pair.start""#) == ["phone.pair.start"])
    #expect(methods.refused(in: #""project.new" "card.comment""#).first == "project.new")
}

/// As crates/forge-proto/src/status.rs has them, and what each call is.
@Test func theMacAppAnswersInForgedsWords() throws {
    #expect(DeskAnswerParams.Answer.allCases.map(\.rawValue) == ["once", "run", "mac", "team", "deny"])
    #expect(DeskAnswerParams.Answer.allCases.filter(\.keeps) == [.run, .mac, .team])
    let sent = { (its: any Encodable & Sendable) in
        try #require(JSONSerialization.jsonObject(with: Wire.encode(its)) as? [String: AnyHashable])
    }
    // forged refuses a field it doesn't know, so none is there without need.
    #expect(
        try sent(DeskAnswerParams(factory: "acme", id: 3, answer: .mac))
            == ["factory": "acme", "id": 3, "answer": "mac"])
    #expect(
        try sent(DeskAnswerParams(factory: "acme", id: 3, answer: .once, command: "ls"))
            == ["factory": "acme", "id": 3, "answer": "once", "command": "ls"])
    #expect(
        try sent(ReplyParams(factory: "acme", id: 3, choice: 2))
            == ["factory": "acme", "id": 3, "choice": 2])
    #expect(
        try sent(ReplyParams(factory: "acme", id: 3, text: "both"))
            == ["factory": "acme", "id": 3, "text": "both"])
    #expect(
        try sent(ProposalEditParams(factory: "acme", id: 3, content: "x"))
            == ["factory": "acme", "id": 3, "content": "x"])
}

@Test func thePhoneCanOnlyAllowOnceOrDeny() {
    #expect(Set(AnswerParams.Answer.allCases.map(\.rawValue)) == ["once", "deny"])
}

@Test(arguments: ["run", "mac", "team", "unknown"])
func thePhoneCannotGrantWiderPermission(scope: String) throws {
    let answer = AnswerParams(factory: "acme", id: 812, answer: .once, requestId: UUID())
    let valid = try Wire.encode(answer)
    #expect(try Wire.decode(AnswerParams.self, from: valid) == answer)
    var fields = try #require(JSONSerialization.jsonObject(with: valid) as? [String: Any])
    fields["answer"] = scope
    let changed = try JSONSerialization.data(withJSONObject: fields)
    #expect(throws: DecodingError.self) { try Wire.decode(AnswerParams.self, from: changed) }
}

@Test(arguments: AnswerParams.Answer.allCases)
func thePhoneCannotSendAnEditedCommand(scope: AnswerParams.Answer) throws {
    let answer = AnswerParams(
        factory: "acme", id: 812, answer: scope, words: "Keep the original", requestId: UUID())
    var fields = try #require(
        JSONSerialization.jsonObject(with: Wire.encode(answer)) as? [String: Any])
    #expect(Set(fields.keys) == ["factory", "id", "answer", "words", "request_id"])
    fields["command"] = "edited"
    let changed = try JSONSerialization.data(withJSONObject: fields)
    let read = try Wire.decode(AnswerParams.self, from: changed)
    #expect(read == answer)
    let sent = try #require(JSONSerialization.jsonObject(with: Wire.encode(read)) as? [String: Any])
    #expect(sent["command"] == nil)
}
