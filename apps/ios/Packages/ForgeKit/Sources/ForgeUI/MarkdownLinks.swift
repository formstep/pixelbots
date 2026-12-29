import ForgeText
import SwiftUI

/// On an address that stands for itself, which is to be hit like a button.
enum Bare: AttributedStringKey {
    typealias Value = URL
    static let name = "forge.bare"
}

/// The same, where the text is laid out.
private struct BareMark: TextAttribute {
    let url: URL
}

extension AttributedString {
    /// The addresses it opens, in order.
    var addresses: [URL] {
        runs.compactMap(\.link).filter { Ink.card(of: $0) == nil }
            .reduce(into: []) { if !$0.contains($1) { $0.append($1) } }
    }
}

extension Text {
    /// `words`, with each bare address marked where it's laid out.
    init(tapping words: AttributedString) {
        guard words.runs.contains(where: { $0[Bare.self] != nil }) else {
            self.init(words)
            return
        }
        self = words.runs[Bare.self].reduce(Text(verbatim: "")) { line, run in
            let (url, range) = run
            let part = Text(AttributedString(words[range]))
            return Text("\(line)\(url.map { part.customAttribute(BareMark(url: $0)) } ?? part)")
        }
    }
}

extension View {
    /// Makes a bare address at least as high to hit as a button. The words
    /// themselves are the system's to tap; what's added is over and under
    /// them.
    @ViewBuilder
    func reached(_ isBare: Bool) -> some View {
        if isBare {
            overlayPreferenceValue(Text.LayoutKey.self) { ReachOfAddresses(layouts: $0) }
                .frame(minHeight: Space.tap)
        } else {
            self
        }
    }
}

struct ReachOfAddresses: View {
    let layouts: Text.LayoutKey.Value

    @Environment(\.openURL) private var openURL

    var body: some View {
        GeometryReader { room in
            ForEach(Array(Self.lines(layouts, room).enumerated()), id: \.offset) { _, line in
                let high = max(Space.tap, line.rect.height)
                Color.clear
                    .contentShape(OverAndUnder(middle: line.rect.height))
                    .onTapGesture { openURL(line.url) }
                    .frame(width: max(Space.tap, line.rect.width), height: high)
                    .position(x: line.rect.midX, y: line.rect.midY)
            }
        }
        .accessibilityHidden(true)
    }

    /// Where each line of an address stands.
    static func lines(
        _ layouts: Text.LayoutKey.Value, _ room: GeometryProxy
    ) -> [(url: URL, rect: CGRect)] {
        layouts.flatMap { anchored in
            let origin = room[anchored.origin]
            return anchored.layout.flatMap { line in
                line.compactMap { run in
                    run[BareMark.self].map {
                        ($0.url, run.typographicBounds.rect.offsetBy(dx: origin.x, dy: origin.y))
                    }
                }
            }
        }
    }
}

/// All of an area but its middle.
struct OverAndUnder: Shape {
    let middle: CGFloat

    func path(in rect: CGRect) -> Path {
        let high = max(0, (rect.height - middle) / 2)
        var path = Path(CGRect(x: rect.minX, y: rect.minY, width: rect.width, height: high))
        path.addRect(CGRect(x: rect.minX, y: rect.maxY - high, width: rect.width, height: high))
        return path
    }
}

/// Asks before an address in it is opened, with the whole address, by what
/// was tapped (docs/spec-ios.md §8.6). VoiceOver says so, and has each
/// address as an action.
struct AsksToOpen: ViewModifier {
    let addresses: [URL]

    static func question(_ url: URL) -> String { "Open \(url.absoluteString)?" }

    @State private var asked: URL?
    @Environment(\.openURL) private var openURL

    func body(content: Content) -> some View {
        content
            .accessibilityHint(Text(verbatim: addresses.isEmpty ? "" : "Asks before opening"))
            .accessibilityActions {
                ForEach(addresses, id: \.self) { url in
                    Button {
                        asked = url
                    } label: {
                        Text(verbatim: "Open \(url.absoluteString)")
                    }
                }
            }
            .environment(
                \.openURL,
                OpenURLAction { url in
                    if Ink.card(of: url) == nil { asked = url } else { openURL(url) }
                    return .handled
                }
            )
            .confirmationDialog(
                Text(verbatim: asked.map(Self.question) ?? ""),
                isPresented: Binding(get: { asked != nil }, set: { if !$0 { asked = nil } }),
                titleVisibility: .visible, presenting: asked
            ) { url in
                Button("Open in Safari") { openURL(url) }
                Button("Cancel", role: .cancel) {}
            }
    }
}
