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
        phones = Set(
            table.prefix(2).flatMap { $0.matches(of: /`([a-z_.]+)`/).map { String($0.1) } })
        let proto = try Repository.text("crates/forge-proto/src/methods.rs")
        forgeds = Set(proto.matches(of: /: &str = "([a-z_]+\.[a-z_]+)"/).map { String($0.1) })
            .subtracting(["run.delta"])
    }

    /// The methods `source` names that a phone may not call.
    func refused(in source: String) -> [String] {
        let quoted = source.matches(of: /"([a-z_]+\.[a-z_]+)"/).map { String($0.1) }
        return quoted.filter { forgeds.contains($0) && !phones.contains($0) }
    }
}

@Test func theListsAreReadWhole() throws {
    let methods = try Methods()
    #expect(methods.phones.count == 33)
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
    let source = #"case move = "card.move"; let a = "bot.list"; let b = "factory.loaded""#
    #expect(methods.refused(in: source) == ["card.move"])
}
