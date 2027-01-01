import ForgeStore
import ForgeText
import SwiftUI

/// What the page you write on shows. Your words go to the lead's chat and say
/// it first, so that "skip this" is about the card you're looking at.
enum Subject: Hashable {
    case project(String)
    case card(Int)

    /// The words as they're sent. A command stays as it's written, and so
    /// does what names the card already.
    func whole(_ text: String) -> String {
        guard !text.hasPrefix("/"), !text.hasPrefix("!") else { return text }
        switch self {
        case .project(let project): return leading("About \(inALine(project)):", text)
        case .card(let number):
            // Only the first few cards a message names count (spec §6.2).
            var counted = Set<Int>()
            for card in cardsNamed(in: text) {
                if card == number { return text }
                counted.insert(card)
                if counted.count == 5 { break }
            }
            return leading("#\(number)", text)
        }
    }
}

extension FactoryStore {
    /// Whether the Mac has it no more, which isn't the same as not read yet.
    func isGone(_ subject: Subject) -> Bool {
        switch subject {
        case .project(let name): projects.value != nil && project(name) == nil
        case .card(let number):
            self[card: number].value == nil && self[card: number].problem != nil
                && boards.value.map { !$0.contains { $0.numbers.contains(number) } } == true
        }
    }
}
