import ForgeText
import SwiftUI

/// The same two-line shape in projects and in the bots' timeline.
struct PhoneWorkLine: View {
    let title: String
    let second: SecondLine
    let look: Look?
    var hasFace = true
    var time: String?
    var number: Int?

    var body: some View {
        HStack(alignment: .top, spacing: Phone.workGap) {
            if hasFace {
                FaceView(look: look, pixel: Pixel.row, isSquare: false)
                    .frame(width: Space.lead, height: Space.lead)
                    .padding(.top, Space.xs)
            }
            VStack(alignment: .leading, spacing: Space.xs) {
                InlineCardTitle(title: title, number: number).type(.body).foregroundStyle(Paint.text)
                SecondLineView(line: second)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            if let time {
                Text(verbatim: time).type(.footnote).foregroundStyle(Paint.muted)
                    .padding(.top, Space.xs)
            }
        }
        .padding(.vertical, Space.s)
        .frame(minHeight: Phone.workRow, alignment: .top)
        .contentShape(.rect)
    }
}
