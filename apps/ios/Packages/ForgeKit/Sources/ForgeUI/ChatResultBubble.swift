import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// The picture and outcome open the result. The number above the
/// outcome opens the underlying card without nesting two buttons.
struct ChatResultBubble: View {
    let store: FactoryStore
    let result: ResultInfo

    @Environment(Whereabouts.self) private var whereabouts

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if result.tainted {
                PhoneResultWarning()
                    .padding(.horizontal, Space.l)
                    .padding(.top, Space.m)
                    .allowsHitTesting(false)
                    .accessibilityHidden(true)
            }
            if result.has(.after) {
                PhoneResultImage(store: store, result: result, side: .after, retries: false)
                    .frame(maxWidth: Fixed.resultPreview.width)
                    .frame(maxHeight: Fixed.resultPreview.height, alignment: .top)
                    .clipShape(.rect(cornerRadius: Corner.picture))
                    .padding(.horizontal, Fixed.resultInset)
                    .padding(.top, Fixed.resultInset)
                    .allowsHitTesting(false)
                    .accessibilityHidden(true)
            }
            VStack(alignment: .leading, spacing: Space.m) {
                HStack(alignment: .firstTextBaseline, spacing: Space.s) {
                    CardNumberLink(number: result.card, alignment: .trailing, leadingInset: Space.l)
                        .anchorPreference(key: NumberBounds.self, value: .bounds) { $0 }
                        .padding(.leading, -Space.l)
                    Text(verbatim: "\(inALine(result.project)) · \(inALine(result.title))")
                        .foregroundStyle(Paint.muted)
                        .fixedSize(horizontal: false, vertical: true)
                        .allowsHitTesting(false)
                        .accessibilityHidden(true)
                }
                .type(.subheadlineSemibold)
                Text(verbatim: inALine(result.words)).type(.headline).foregroundStyle(Paint.text)
                    .fixedSize(horizontal: false, vertical: true)
                    .allowsHitTesting(false)
                    .accessibilityHidden(true)
                ChatActionLabel(title: "See details")
                    .allowsHitTesting(false)
                    .accessibilityHidden(true)
            }
            .padding(.horizontal, Space.l)
            .padding(.bottom, Space.m)
            .padding(.top, Space.xs)
        }
        .frame(maxWidth: Fixed.resultBubble, alignment: .leading)
        .multilineTextAlignment(.leading)
        .backgroundPreferenceValue(NumberBounds.self) { anchor in
            GeometryReader { room in
                let hole = anchor.map { room[$0].insetBy(dx: -Space.s, dy: -Space.s) }
                outcome(excluding: hole)
            }
        }
    }

    private func outcome(excluding hole: CGRect?) -> some View {
        Button { whereabouts.push(.card(result.card)) } label: {
            Color.clear
        }
        .buttonStyle(ChatPanelStyle(outlined: true, excluding: hole))
        .accessibilityLabel(Text(verbatim: "\(result.tainted ? PhoneResultWarning.words + " " : "")\(inALine(result.bot)), \(inALine(result.project)), card \(result.card), \(inALine(result.title)). \(inALine(result.words)) See details"))
        .accessibilityHint("Opens the work")
        .accessibilitySortPriority(1)
    }
}

/// Reserve the number and its gutter when hit testing the result behind it.
private struct NumberBounds: PreferenceKey {
    static var defaultValue: Anchor<CGRect>? { nil }

    static func reduce(value: inout Anchor<CGRect>?, nextValue: () -> Anchor<CGRect>?) {
        value = value ?? nextValue()
    }
}

private struct PanelHitArea: Shape {
    let excluding: CGRect?

    func path(in rect: CGRect) -> Path {
        let panel = RoundedRectangle(cornerRadius: Corner.bubble).path(in: rect)
        guard let excluding else { return panel }
        return panel.subtracting(Path(excluding))
    }
}

/// Highlight only the fill, keeping text, screenshots and the edge unchanged.
struct ChatPanelStyle: ButtonStyle {
    var outlined = false
    var excluding: CGRect?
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
            .clickable(in: PanelHitArea(excluding: excluding))
            .pointed($over)
    }
}
