import ForgeText
import ForgeWire
import SwiftUI

/// Date, subordinate to the numbered title.
struct ResultCaption: View {
    let result: ResultInfo
    let moment: Moment

    var body: some View {
        Text(verbatim: moment.heading(result.atMs)).foregroundStyle(Paint.muted)
    }
}
