import Foundation
import ForgeWire

/// A project or card named in a prompt. A reference alone opens it on the
/// Mac; embedded in your words it's just part of the message.
public enum Reference: Hashable, Sendable {
    case project(String)
    case card(Int)

    public var written: String {
        switch self {
        case .project(let name): "#\(name)"
        case .card(let number): "#\(number)"
        }
    }

    public static func read(_ text: String, projects: [String], cards: [CardInfo]) -> Reference? {
        let text = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard text.first == "#" else { return nil }
        let name = String(text.dropFirst())
        if projects.contains(name) { return .project(name) }
        if let number = Int(name), String(number) == name, cards.contains(where: { $0.number == number }) {
            return .card(number)
        }
        return nil
    }
}
