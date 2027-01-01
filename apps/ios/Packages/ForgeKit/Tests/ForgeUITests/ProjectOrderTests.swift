import ForgeWire
import Foundation
import Testing

@testable import ForgeUI

@MainActor struct ProjectOrderTests {
    private func project(_ name: String) throws -> ProjectInfo {
        var made = try JSONSerialization.jsonObject(with: Data("""
            {"name":"\(name)","about":"","main":false,"quiet":false,"waits":false,"open":0,"lastAtMs":1}
            """.utf8)) as? [String: Any] ?? [:]
        made["bots"] = [String]()
        return try JSONDecoder().decode(ProjectInfo.self, from: JSONSerialization.data(withJSONObject: made))
    }

    private func names(_ order: ProjectOrder, _ part: ProjectOrder.Part, _ all: [ProjectInfo]) -> [String] {
        order.sorted(part, all: all, busy: all, in: "acme").map(\.name)
    }

    @Test func pinnedAndMovedProjectsStayWhereYouPutThem() throws {
        let suite = "ProjectOrderTests.\(UUID())"
        let defaults = try #require(UserDefaults(suiteName: suite))
        defer { defaults.removePersistentDomain(forName: suite) }
        let all = try ["a", "b", "c", "d"].map(project)
        let order = ProjectOrder(keptIn: defaults)
        order.open("acme")
        #expect(names(order, .others, all) == ["a", "b", "c", "d"])

        order.pin("c", true, in: "acme")
        order.pin("a", true, in: "acme")
        #expect(names(order, .pinned, all) == ["c", "a"])
        #expect(names(order, .others, all) == ["b", "d"])

        // Dropped before another, last, and from one part into the other.
        order.move(["a"], to: .pinned, before: "c", shown: ["c", "a"], in: "acme")
        #expect(names(order, .pinned, all) == ["a", "c"])
        order.move(["b"], to: .others, before: nil, shown: ["b", "d"], in: "acme")
        #expect(names(order, .others, all) == ["d", "b"])
        order.move(["c"], to: .others, before: "b", shown: ["d", "b"], in: "acme")
        #expect(names(order, .pinned, all) == ["a"])
        #expect(names(order, .others, all) == ["d", "c", "b"])

        let again = ProjectOrder(keptIn: defaults)
        again.open("acme")
        #expect(names(again, .pinned, all) == ["a"])
        #expect(names(again, .others, all) == ["d", "c", "b"])
        // Another factory has its own, a new project comes first, and one
        // that's gone leaves no gap.
        again.open("other")
        #expect(again.sorted(.pinned, all: all, busy: all, in: "other").isEmpty)
        #expect(names(again, .others, try ["b", "new", "d"].map(project)) == ["new", "d", "b"])
    }
}
