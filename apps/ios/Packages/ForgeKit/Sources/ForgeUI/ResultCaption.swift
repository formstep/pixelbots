import ForgeText
import ForgeWire
import SwiftUI

/// A result always credits the same pixelbot in the preview and the full list.
struct ResultCaption: View {
    let result: ResultInfo
    let moment: Moment
    let looks: Looks
    var onPanel = false

    var body: some View {
        Flowing {
            PhoneBotName(bot: result.bot, looks: looks)
                .metadataChip(onPanel: onPanel)
            Text(verbatim: moment.heading(result.atMs)).type(.subheadline)
                .metadataChip(onPanel: onPanel)
        }
        .foregroundStyle(Paint.muted)
    }
}
