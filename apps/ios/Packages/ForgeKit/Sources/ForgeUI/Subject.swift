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
        case .project(let project): return "About \(inALine(project)): \(text)"
        case .card(let number):
            let name = "#\(number)"
            let isNamed = text.ranges(of: name).contains { text[$0.upperBound...].first?.isNumber != true }
            return isNamed ? text : "\(name) \(text)"
        }
    }
}
