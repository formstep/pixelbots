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
        if let card {
            DeskRowGround(isChosen: false, hangs: true) {
                HStack(spacing: Space.m) {
                    if hasFace {
                        Button(action: open) { face.contentShape(.rect) }
                            .buttonStyle(.plain)
                            .accessibilityHidden(true)
                    }
                    HStack(alignment: .firstTextBaseline, spacing: Space.s) {
                        CardNumberLink(number: card).type(.callout)
                        row.buttonStyle(.plain)
                    }
                }
            }
        } else {
            row.buttonStyle(DeskRowStyle(hangs: true))
        }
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
            if hasFace && card == nil { face }
            VStack(alignment: .leading, spacing: 0) {
                Text(verbatim: inALine(title)).type(.body).foregroundStyle(Paint.text)
                HStack(spacing: Space.xs) {
                    if let mark {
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
