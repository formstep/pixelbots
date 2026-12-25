import Foundation
import Repository
import Testing

@testable import ForgeWire

/// What a phone may call, and every method forged has, from their sources.
struct Methods {
    var phones: Set<String>
    var forgeds: Set<String>

    init() throws {
        // §5.4 says its list is ADR 42's. The ADR has it in prose.
        let spec = try Repository.text("docs/spec-relay.md")
        let section = try #require(spec.split(separator: "### 5.4 What a phone may call").last)
        let table = section.split(separator: "\n").filter {
            $0.hasPrefix("| Read |") || $0.hasPrefix("| Write |")
        }
        try #require(table.count >= 2)
        phones = try Self.withADR46(
            Set(table.prefix(2).flatMap { $0.matches(of: /`([a-z_.]+)`/).map { String($0.1) } }))
        let proto = try Repository.text("crates/forge-proto/src/methods.rs")
        forgeds = Set(proto.matches(of: /: &str = "([a-z_]+\.[a-z_]+)"/).map { String($0.1) })
            .subtracting(["run.delta"])
    }

    /// §5.4's list as ADR 46 changes it. docs/design/projects.md says how, and
    /// §5.4 doesn't have it yet. Once it has any of it, this fails: then
    /// it's to go, so that the app is held to §5.4 alone.
    private static func withADR46(_ listed: Set<String>) throws -> Set<String> {
        let design = try Repository.text("docs/design/projects.md")
            .split(whereSeparator: \.isWhitespace).joined(separator: " ")
        let new = try #require(
            design.firstMatch(of: /`([a-z_.]+)` takes the place of `([a-z_.]+)`/))
        let gone = try #require(design.firstMatch(of: /`([a-z_.]+)` and `([a-z_.]+)` go\./))
        let (added, left) = (String(new.1), [new.2, gone.1, gone.2].map { String($0) })
        try #require(!listed.contains(added), "§5.4 has \(added): `withADR46` can go")
        try #require(listed.isSuperset(of: left), "§5.4 has \(left) no more: `withADR46` can go")
        return listed.subtracting(left).union([added])
    }

    /// The methods `source` names that a phone may not call.
    func refused(in source: String) -> [String] {
        let quoted = source.matches(of: /"([a-z_]+\.[a-z_]+)"/).map { String($0.1) }
        return quoted.filter { forgeds.contains($0) && !phones.contains($0) }
    }
}

@Test func theListsAreReadWhole() throws {
    let methods = try Methods()
    #expect(methods.phones.count == 31)
    #expect(methods.phones.isSuperset(of: ["session.hello", "image.get", "phone.push"]))
    #expect(methods.forgeds.count > 80)
}

@Test func everyMethodTheAppNamesIsOneAPhoneMayCall() throws {
    let methods = try Methods()
    for method in Method.allCases {
        #expect(methods.phones.contains(method.rawValue), "\(method)")
    }
    let package = try Repository.swift(under: "apps/ios/Packages/ForgeKit/Sources")
    let app = try Repository.swift(under: "apps/ios/App")
    #expect(package.contains { $0.path == "Method.swift" })
    for file in package + app {
        #expect(methods.refused(in: file.text) == [], "\(file.path)")
    }
}

@Test func aMethodAPhoneMayNotCallIsFound() throws {
    let methods = try Methods()
    let source = #"case move = "card.move"; let a = "project.list"; let b = "factory.loaded""#
    #expect(methods.refused(in: source) == ["card.move"])
    #expect(methods.refused(in: #""project.new" "card.comment""#).first == "project.new")
}
