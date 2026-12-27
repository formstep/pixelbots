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
    #expect(methods.phones.isSuperset(of: ["session.hello", "approval.resolve", "usage.limits"]))
    #expect(methods.forgeds.isSuperset(of: methods.phones))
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
