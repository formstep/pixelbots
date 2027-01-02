import ForgeText
import ForgeWire
import SwiftUI

/// Date and optional author, subordinate to the numbered title.
struct ResultCaption: View {
    let result: ResultInfo
    let moment: Moment
    var showingBot = false

    var body: some View {
        let bot = showingBot ? "\(inALine(result.bot)) · " : ""
        Text(verbatim: bot + moment.heading(result.atMs)).foregroundStyle(Paint.muted)
    }
}
