import ForgeText
import SwiftUI

/// Work in a project and in the bots' timeline shares the same title and metadata.
struct PhoneWorkLine: View {
    let title: String
    let second: SecondLine
    let look: Look?
    var hasFace = true
    var time: String?
    var number: Int?

    /// A failed run can carry an explanation after its status. Give that prose its own line.
    private var byline: (line: SecondLine, failed: Bool, outcome: String?) {
        guard case .status(let state) = second.parts.first, state.mark == .failed else {
            return (second, false, nil)
        }
        if second.parts.count == 2, case .words(let outcome) = second.parts[1] {
            return (SecondLine(.status(state)), true, outcome)
        }
        return (second, true, nil)
    }

    var body: some View {
        let metadata = byline
        HStack(alignment: .top, spacing: Phone.workGap) {
            if hasFace {
                FaceView(look: look, pixel: Pixel.row, isSquare: false)
                    .frame(width: Space.lead, height: Space.lead)
                    .padding(.top, Space.xs)
            }
            VStack(alignment: .leading, spacing: Space.s) {
                InlineCardTitle(title: title, number: number).type(.body).foregroundStyle(Paint.text)
                Flowing {
                    if !metadata.line.parts.isEmpty {
                        SecondLineView(line: metadata.line)
                            .metadataChip(failed: metadata.failed)
                    }
                    if let time {
                        Text(verbatim: time).type(.subheadline).foregroundStyle(Paint.muted)
                            .metadataChip()
                    }
                }
                if let outcome = metadata.outcome {
                    Text(verbatim: held(outcome)).type(.subheadline).foregroundStyle(Paint.muted)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(.vertical, Space.s)
        .frame(minHeight: Phone.workRow, alignment: .top)
        .contentShape(.rect)
    }
}
