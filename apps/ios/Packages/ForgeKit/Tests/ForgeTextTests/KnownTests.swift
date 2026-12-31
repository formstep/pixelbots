import AskSamples
import CoreFoundation
import Foundation
import Testing

@testable import ForgeText
@testable import ForgeWire

// `Known` says which fields of an ask the app knows. These hold it to the
// screen: whatever it calls known, an ask's page says (docs/spec-ios.md §6.7).

private let moment = Moment(
    Date(timeIntervalSince1970: 100_000),
    calendar: {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = .gmt
        return calendar
    }())

private func page(_ info: ApprovalInfo) -> AskPage {
    let place = AskPlace(card: 85, title: "Check the file in Excel", project: "shop")
    return AskPage(info, place, .bot(lead), moment)
}

/// Each field changed by itself, in every kind of ask, changes what's on the
/// screen, unless `Known` says why it doesn't.
@Test func whatTheAppKnowsOfAnAskItsPageSays() throws {
    var (said, unsaid) = (Set<String>(), Set<String>())
    for (kind, asks) in Asks.all {
        for ask in asks {
            let before = page(try Asks.info(ask))
            let json = try JSONSerialization.jsonObject(with: Data(ask.utf8))
            for change in changes(of: json, as: Known.ask) {
                let changed = try Asks.text(change.json)
                let info = try Asks.info(changed)
                #expect(!info.holdsMore, "\(kind), \(change.path): \(changed)")
                let isSaid = page(info) != before
                if change.isUnsaid {
                    unsaid.insert(change.path)
                    #expect(!isSaid, "\(change.path) is said: `Known` can say so")
                } else if isSaid {
                    said.insert(change.path)
                }
            }
        }
    }
    let known = leaves(of: Known.ask)
    #expect(known.count > 100, "else this shows nothing")
    for leaf in known.sorted(by: { $0.path < $1.path }) {
        if leaf.isUnsaid {
            #expect(unsaid.contains(leaf.path), "no sample has \(leaf.path)")
        } else {
            #expect(said.contains(leaf.path), "no page says \(leaf.path)")
        }
    }
}

/// Whatever else an ask's page would say of who answers, that not all of it
/// is shown comes before it, and there's no answer.
@Test(arguments: Asks.all.keys.sorted())
func anAskThatHoldsMoreTakesNoAnswer(kind: String) throws {
    for ask in try #require(Asks.all[kind]) {
        let whole = page(try Asks.info(ask))
        var json = try #require(
            JSONSerialization.jsonObject(with: Data(ask.utf8)) as? [String: Any])
        json["surprise"] = 1
        let more = page(try Asks.info(Asks.text(json)))
        #expect(more.answers == nil && more.under(.notYet, canSend: false).isEmpty)
        #expect(!more.isOff(.notYet, canSend: false))
        #expect(
            more.onMac
                == .init(
                    head: "Answer this on your Mac",
                    why: "This version of the app can't show all of it. Updating the app may."))
        // What it does know is still there.
        #expect((more.head, more.place) == (whole.head, whole.place))
        #expect(more.warnings == whole.warnings && more.box == whole.box && more.facts == whole.facts)
        #expect(more.notes.suffix(whole.notes.count) == whole.notes[...])
    }
}

@Test func linesLeftOutAreSaidBesideWhatTheAppDoesntKnow() throws {
    let write = #"{"new": false, "empty": false, "added": 1, "removed": 0, "diff": [], "more": 12}"#
    let file = #"{"kind": "file", "op": "write", "path": "a", "write": \#(write), "also": 1}"#
    let asked = page(try Asks.info(Asks.permission(file)))
    #expect(asked.notes == ["12 more changed lines aren't shown here."])
    #expect(asked.onMac?.head == "Answer this on your Mac" && asked.answers == nil)
}

// MARK: Walking an ask beside what's known of it

private struct Change {
    var path: String
    var json: Any
    var isUnsaid = false
}

private struct Leaf: Hashable {
    var path: String
    var isUnsaid = false
}

/// Everything that's known, by where it stands in an ask.
private func leaves(of known: Known, at path: String = "") -> Set<Leaf> {
    let below = { (fields: [String: Known], path: String) in
        fields.reduce(into: Set<Leaf>()) { all, field in
            all.formUnion(leaves(of: field.value, at: "\(path).\(field.key)"))
        }
    }
    switch known {
    case .value, .word: return [Leaf(path: path)]
    case .wordOr(_, let known): return leaves(of: known, at: path).union([Leaf(path: "\(path)=word")])
    case .each(let known): return leaves(of: known, at: path)
    case .fields(let fields), .one(let fields): return below(fields, path)
    case .kinds(let kinds):
        return kinds.reduce(into: []) { all, kind in
            all.formUnion(below(kind.value, "\(path)<\(kind.key)>"))
        }
    case .unsaid(_, let known):
        return Set(leaves(of: known, at: path).map { Leaf(path: $0.path, isUnsaid: true) })
    }
}

/// `json` with each of its values changed, one at a time.
private func changes(of json: Any, as known: Known, at path: String = "") -> [Change] {
    if json is NSNull { return [] }
    switch known {
    case .value:
        guard let list = json as? [Any] else { return [Change(path: path, json: another(json))] }
        return each(of: list) { changes(of: $0, as: .value, at: path) }
    case .word(let words):
        return words.subtracting([json as? String ?? ""]).map { Change(path: path, json: $0) }
    case .wordOr(let words, let known):
        guard json is String else { return changes(of: json, as: known, at: path) }
        return changes(of: json, as: .word(words), at: "\(path)=word")
    case .each(let known):
        return each(of: json as? [Any] ?? []) { changes(of: $0, as: known, at: path) }
    case .fields(let fields), .one(let fields):
        return changes(of: json, as: fields, at: path)
    case .kinds(let kinds):
        let kind = (json as? [String: Any])?["kind"] as? String ?? ""
        return changes(of: json, as: kinds[kind] ?? [:], at: "\(path)<\(kind)>")
    case .unsaid(_, let known):
        return changes(of: json, as: known, at: path).map {
            Change(path: $0.path, json: $0.json, isUnsaid: true)
        }
    }
}

private func changes(of json: Any, as fields: [String: Known], at path: String) -> [Change] {
    let object = json as? [String: Any] ?? [:]
    return object.flatMap { key, value -> [Change] in
        guard let known = fields[inSwift(key)] else { return [] }
        return changes(of: value, as: known, at: "\(path).\(inSwift(key))").map { change in
            var change = change
            var object = object
            object[key] = change.json
            change.json = object
            return change
        }
    }
}

private func each(of list: [Any], _ changes: (Any) -> [Change]) -> [Change] {
    list.indices.flatMap { at in
        changes(list[at]).map { change in
            var change = change
            var list = list
            list[at] = change.json
            change.json = list
            return change
        }
    }
}

/// `sets_off` is `setsOff`, as the decoder has it.
private func inSwift(_ key: String) -> String {
    let words = key.split(separator: "_").map(String.init)
    return words.dropFirst().reduce(words.first ?? "") { $0 + $1.prefix(1).uppercased() + $1.dropFirst() }
}

private func another(_ value: Any) -> Any {
    if let text = value as? String { return "z\(text)" }
    let number = value as? NSNumber ?? 0
    if CFGetTypeID(number) == CFBooleanGetTypeID() { return !number.boolValue }
    // Of a time an hour, as a screen says no less than a minute.
    return number.intValue + (number.intValue > 1_000_000 ? 3_600_000 : 1)
}
