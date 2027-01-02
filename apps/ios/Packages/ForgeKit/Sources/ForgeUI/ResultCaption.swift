import ForgeText
import ForgeWire
import SwiftUI

/// In a project the heading already names the project. The number is
/// underlined in links, plain when already reading the card itself.
struct ResultCaption {
    let number: Int
    let suffix: String

    init(_ result: ResultInfo, at moment: Moment, showingBot: Bool = false) {
        number = result.card
        let bot = showingBot ? "\(inALine(result.bot)) · " : ""
        suffix = " · \(bot)\(moment.heading(result.atMs))"
    }

    var words: String { "#\(number)\(suffix)" }
    var link: Text { Text("\(Text.cardNumber(number))\(Text(verbatim: suffix))") }
}
