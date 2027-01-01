import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// One destination, including the whole After picture. Never a picture
/// viewer or a retry button nested inside the work's button.
struct ChatResultBubble: View {
    let store: FactoryStore
    let result: ResultInfo

    @Environment(Whereabouts.self) private var whereabouts
    @Environment(\.isDesk) private var isDesk
    @Environment(\.measures) private var measures

    var body: some View {
        Button { whereabouts.push(.card(result.card)) } label: {
            VStack(alignment: .leading, spacing: 0) {
                if result.tainted {
                    PhoneResultWarning()
                        .padding(.horizontal, Space.l)
                        .padding(.top, Space.m)
                }
                if result.has(.after) {
                    PhoneResultImage(store: store, result: result, side: .after, retries: false)
                        .frame(width: Fixed.resultPreview.width)
                        .frame(maxHeight: Fixed.resultPreview.height, alignment: .top)
                        .clipShape(.rect(cornerRadius: Corner.picture))
                        .padding(.horizontal, Fixed.resultInset)
                        .padding(.top, Fixed.resultInset)
                }
                VStack(alignment: .leading, spacing: Space.xs) {
                    Text(verbatim: inALine(result.words)).type(.headline).foregroundStyle(Paint.text)
                        .fixedSize(horizontal: false, vertical: true)
                    HStack(alignment: .firstTextBaseline, spacing: Space.xs) {
                        Symbol.brief.drawn(beside: .footnote, measures)
                        Text(verbatim: "#\(result.card) · \(inALine(result.title))")
                            .type(.footnote).fixedSize(horizontal: false, vertical: true)
                    }
                    .foregroundStyle(Paint.muted)
                    HStack(spacing: Space.xs) {
                        Symbol.done.drawn(beside: .footnote, measures).foregroundStyle(Paint.good)
                        Text(verbatim: inALine(result.project)).type(.footnote).foregroundStyle(Paint.muted)
                        Spacer(minLength: Space.s)
                        Symbol.opens.drawn(beside: .footnote, measures).foregroundStyle(Paint.muted)
                    }
                }
                .padding(.horizontal, Space.l)
                .padding(.vertical, Space.m)
            }
            .frame(width: isDesk && !result.has(.after) ? Desk.resultText : Fixed.resultBubble, alignment: .leading)
            .background(Paint.panel, in: .rect(cornerRadius: Corner.bubble))
            .overlay { RoundedRectangle(cornerRadius: Corner.bubble).strokeBorder(Paint.fieldEdge, lineWidth: Space.hair) }
            .contentShape(.rect(cornerRadius: Corner.bubble))
            .multilineTextAlignment(.leading)
        }
        .buttonStyle(.plain)
        .hovered(Corner.bubble)
        .accessibilityLabel(Text(verbatim: "\(result.tainted ? PhoneResultWarning.words + " " : "")\(inALine(result.bot)), \(inALine(result.words)), \(inALine(result.project)), card \(result.card), \(inALine(result.title))"))
        .accessibilityHint("Opens the work")
    }
}
