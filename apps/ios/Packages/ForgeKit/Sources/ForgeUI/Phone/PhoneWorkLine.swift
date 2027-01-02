import ForgeText
import SwiftUI

/// The same two-line shape in projects and in the bots' timeline.
struct PhoneWorkLine: View {
    let title: String
    let second: SecondLine
    let look: Look?
    var hasFace = true
    var time: String?
    var fillsWidth = true

    var body: some View {
        HStack(alignment: .top, spacing: Phone.workGap) {
            if hasFace {
                FaceView(look: look, pixel: Pixel.row, isSquare: false)
                    .frame(width: Space.lead, height: Space.lead)
                    .padding(.top, Space.xs)
            }
            VStack(alignment: .leading, spacing: Space.xs / 2) {
                Text(verbatim: title).type(.body).foregroundStyle(Paint.text)
                SecondLineView(line: second)
            }
            .frame(maxWidth: fillsWidth ? .infinity : nil, alignment: .leading)
            if let time {
                Text(verbatim: time).type(.footnote).foregroundStyle(Paint.muted)
                    .padding(.top, Space.m)
            }
        }
        .padding(.vertical, Space.s)
        .frame(minHeight: Phone.workRow, alignment: .top)
        .contentShape(.rect)
    }
}
