import SwiftUI

/// Lay out the number in the title itself, so it follows the final word
/// even when the title wraps or the subtitle is wider.
struct InlineCardTitle: View {
    let title: String
    let number: Int?
    var current = false

    @Environment(\.measures) private var measures
    @Environment(\.isDeskChosen) private var isChosen

    static func name(_ title: String, number: Int?) -> String {
        guard let number, title.isEmpty || title == "#\(number)" else { return title }
        return "Card"
    }

    var body: some View {
        let title = Self.name(title, number: number)
        let words = Text(verbatim: title)
        if let number {
            let suffix = Text(verbatim: "#\(number)")
                .font(measures.font(.subheadline))
                .foregroundStyle(isChosen ? Paint.text : .muted)
                .underline(!current)
                .customAttribute(NumberMark())
            Text("\(words)\u{00a0}\(suffix)")
                // The sibling button speaks the number separately.
                .accessibilityLabel(Text(verbatim: title))
                .multilineTextAlignment(.leading)
                .fixedSize(horizontal: false, vertical: true)
                .overlayPreferenceValue(Text.LayoutKey.self) { layouts in
                    if !current {
                        GeometryReader { room in
                            if let rect = bounds(layouts, in: room) {
                                Color.clear
                                    .frame(width: rect.width, height: rect.height)
                                    .anchorPreference(key: NumberPosition.self, value: .bounds) {
                                        NumberPosition(number: number, anchor: $0)
                                    }
                                    .position(x: rect.midX, y: rect.midY)
                            }
                        }
                        .allowsHitTesting(false)
                    }
                }
        } else {
            words
        }
    }

    private struct NumberMark: TextAttribute {}

    private func bounds(_ layouts: Text.LayoutKey.Value, in room: GeometryProxy) -> CGRect? {
        var box = CGRect.null
        for item in layouts {
            let origin = room[item.origin]
            for line in item.layout {
                for run in line where run[NumberMark.self] != nil {
                    let rect = run.typographicBounds.rect
                    box = box.union(rect.offsetBy(dx: origin.x, dy: origin.y))
                }
            }
        }
        return box.isNull ? nil : box
    }
}

private struct NumberPosition: PreferenceKey {
    let number: Int
    let anchor: Anchor<CGRect>

    static var defaultValue: Self? { nil }
    static func reduce(value: inout Self?, nextValue: () -> Self?) {
        value = value ?? nextValue()
    }
}

/// The overlay is a sibling of the whole-row action. Outside the ink, the
/// row remains the target, including its padding and any unfilled space.
extension View {
    func opensInlineCard() -> some View {
        overlayPreferenceValue(NumberPosition.self) { position in
            if let position {
                GeometryReader { room in
                    InlineCardAction(number: position.number, rect: room[position.anchor])
                }
            }
        }
        .transformPreference(NumberPosition.self) { $0 = nil }
    }
}

private struct InlineCardAction: View {
    let number: Int
    let rect: CGRect

    @Environment(Whereabouts.self) private var whereabouts
    @Environment(\.isDesk) private var isDesk

    var body: some View {
        let side: CGFloat = isDesk ? 0 : Space.tap
        Button { whereabouts.push(.originalCard(number)) } label: {
            Color.clear
                .frame(width: rect.width, height: rect.height)
                .contentShape(.interaction, .rect)
                .frame(minWidth: side, minHeight: side)
                .contentShape(.accessibility, .rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text(verbatim: "Open card #\(number)"))
        .position(x: rect.midX, y: rect.midY)
    }
}
