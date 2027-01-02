#if os(macOS)
import ForgeStore
import ForgeText
import SwiftUI

/// The same work row in Projects and in every bot's timeline.
struct DeskWorkRow: View {
    let store: FactoryStore
    let title: String
    let bot: String?
    let under: String
    var card: Int?
    var mark: PixelMark?
    var time: String?
    var hasFace = true
    var works = false
    let open: () -> Void

    @Environment(\.measures) private var measures

    var body: some View {
        row.buttonStyle(DeskRowStyle(hangs: true))
            .opensInlineCard()
    }

    private var face: some View {
        FaceView(look: bot.flatMap { store.looks[$0] }, pixel: Pixel.row, works: works)
    }

    private var row: some View {
        Button(action: open) {
            label
        }
        .accessibilityElement(children: .combine)
    }

    private var label: some View {
        HStack(spacing: Space.m) {
            if hasFace { face }
            VStack(alignment: .leading, spacing: 0) {
                InlineCardTitle(title: inALine(title), number: card).type(.body).foregroundStyle(Paint.text)
                HStack(spacing: Space.xs) {
                    if works && mark == nil {
                        StateMark(standing: .working).accessibilityHidden(true)
                    } else if let mark {
                        Text(mark, pixel: Pixel.of(measures.footnote.size))
                            .foregroundStyle(mark == .dot ? Paint.attention : .failed)
                    }
                    Text(verbatim: inALine(under))
                        .foregroundStyle(mark == .dot ? Paint.text : .muted)
                }
                .type(.footnote)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            if let time {
                Text(verbatim: time).type(.footnote).foregroundStyle(Paint.muted)
            }
        }
        .multilineTextAlignment(.leading)
        .padding(.vertical, Space.xs)
        .contentShape(.rect)
    }
}
#endif
