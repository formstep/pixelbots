import ForgeText
import ForgeWire
import SwiftUI

/// The number opens the original card. Keep it outside the result button.
struct ResultCaption: View {
    let result: ResultInfo
    let moment: Moment
    var showingBot = false

    var alignment: Alignment = .leading

    var body: some View {
        let bot = showingBot ? "\(inALine(result.bot)) · " : ""
        CardNumberLink(number: result.card, caption: bot + moment.heading(result.atMs), alignment: alignment)
    }
}
