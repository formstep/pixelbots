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
                        .frame(maxWidth: Fixed.resultPreview.width)
                        .frame(maxHeight: Fixed.resultPreview.height, alignment: .top)
                        .clipShape(.rect(cornerRadius: Corner.picture))
                        .padding(.horizontal, Fixed.resultInset)
                        .padding(.top, Fixed.resultInset)
                }
                VStack(alignment: .leading, spacing: Space.m) {
                    Text(verbatim: "\(inALine(result.project)) · #\(result.card) · \(inALine(result.title))")
                        .type(.subheadlineSemibold).foregroundStyle(Paint.muted)
                        .fixedSize(horizontal: false, vertical: true)
                    Text(verbatim: inALine(result.words)).type(.headline).foregroundStyle(Paint.text)
                        .fixedSize(horizontal: false, vertical: true)
                    ChatActionLabel(title: "See details")
                }
                .padding(.horizontal, Space.l)
                .padding(.vertical, Space.m)
            }
            .frame(maxWidth: Fixed.resultBubble, alignment: .leading)
            .multilineTextAlignment(.leading)
        }
        .buttonStyle(ChatPanelStyle(outlined: true))
        .accessibilityLabel(Text(verbatim: "\(result.tainted ? PhoneResultWarning.words + " " : "")\(inALine(result.bot)), \(inALine(result.project)), card \(result.card), \(inALine(result.title)). \(inALine(result.words)) See details"))
        .accessibilityHint("Opens the work")
    }
}

/// Highlight only the fill, keeping text, screenshots and the edge unchanged.
struct ChatPanelStyle: ButtonStyle {
    var outlined = false
    @Environment(\.isEnabled) private var enabled
    @Environment(\.isDesk) private var isDesk
    @Environment(\.isPressed) private var isPressed
    @State private var over = false

    func makeBody(configuration: Configuration) -> some View {
        let shape = RoundedRectangle(cornerRadius: Corner.bubble)
        let pressed = configuration.isPressed || isPressed
        let emphasis = !enabled ? 0.0 : pressed ? 1.0 : isDesk && over ? 0.5 : 0.0
        configuration.label
            .background {
                shape.fill(Paint.panel)
                shape.fill(Paint.raised).opacity(emphasis)
                    .animation(Desk.quick, value: emphasis)
                if outlined { shape.strokeBorder(Paint.fieldEdge, lineWidth: Space.hair) }
            }
            .clickable(in: shape)
            .pointed($over)
    }
}
