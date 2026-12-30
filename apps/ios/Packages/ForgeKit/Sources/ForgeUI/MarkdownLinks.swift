import ForgeStore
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
        var found: Set<URL> = []
        return runs.compactMap(\.link).filter {
            Ink.card(of: $0) == nil && found.insert($0).inserted
        }
    }
}

extension Text {
    /// `words`, with each bare address marked where it's laid out.
    init(tapping words: AttributedString) {
        guard words.runs.contains(where: { $0[Bare.self] != nil }) else {
            self.init(words)
            return
        }
        let parts = words.runs[Bare.self].map { url, range in
            let part = Text(AttributedString(words[range]))
            return url.map { part.customAttribute(BareMark(url: $0)) } ?? part
        }
        self = Self.joined(parts[...])
    }

    /// In halves: one text in another for each of a thousand addresses would
    /// be that deep.
    private static func joined(_ parts: ArraySlice<Text>) -> Text {
        guard parts.count > 1 else { return parts.first ?? Text(verbatim: "") }
        let half = parts.startIndex + parts.count / 2
        return Text("\(joined(parts[..<half]))\(joined(parts[half...]))")
    }
}

extension View {
    /// Makes a bare address on a line of its own as high to hit as a button.
    /// The words themselves are the system's to tap; what's added is over and
    /// under them, in the text's own room.
    @ViewBuilder
    func reached(_ isBare: Bool) -> some View {
        if isBare {
            frame(minHeight: Space.tap)
                .overlayPreferenceValue(Text.LayoutKey.self) { ReachOfAddresses(layouts: $0) }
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
            let bounds = CGRect(origin: .zero, size: room.size)
            let areas = AddressLine.all(layouts, room).flatMap { line in
                line.overAndUnder(in: bounds).map { (url: line.url, rect: $0) }
            }
            ForEach(Array(areas.enumerated()), id: \.offset) { _, area in
                Color.clear
                    .contentShape(.rect)
                    .onTapGesture { openURL(area.url) }
                    .frame(width: area.rect.width, height: area.rect.height)
                    .position(x: area.rect.midX, y: area.rect.midY)
            }
        }
        .accessibilityHidden(true)
    }
}

/// Where a line of a bare address stands in its text.
struct AddressLine {
    let url: URL
    let rect: CGRect
    /// Whether the text has no line over it, and none under it.
    let isFirst: Bool
    let isLast: Bool

    /// The room its text has over it and under it, up to `bounds`. Never
    /// where another line is, nor outside: a tap there would open this
    /// address in place of the one that's seen.
    func overAndUnder(in bounds: CGRect) -> [CGRect] {
        let over = isFirst ? rect.minY - bounds.minY : 0
        let under = isLast ? bounds.maxY - rect.maxY : 0
        return [(bounds.minY, over), (rect.maxY, under)].filter { $0.1 > 0 }.map {
            CGRect(x: rect.minX, y: $0, width: rect.width, height: $1)
        }
    }

    static func all(_ layouts: Text.LayoutKey.Value, _ room: GeometryProxy) -> [AddressLine] {
        layouts.flatMap { anchored in
            let origin = room[anchored.origin]
            return anchored.layout.enumerated().flatMap { at, line in
                let high = line.typographicBounds.rect
                return line.compactMap { run -> AddressLine? in
                    guard let mark = run[BareMark.self] else { return nil }
                    let wide = run.typographicBounds.rect
                    let rect = CGRect(
                        x: wide.minX, y: high.minY, width: wide.width, height: high.height)
                    return AddressLine(
                        url: mark.url, rect: rect.offsetBy(dx: origin.x, dy: origin.y),
                        isFirst: at == 0, isLast: at == anchored.layout.count - 1)
                }
            }
        }
    }
}

extension FactoryStore {
    /// The cards a text of `talk` may name, which open. Not the one it's on:
    /// you're there.
    func linkedCards(in talk: Talk) -> Set<Int> {
        var numbers = Set((boards.value ?? []).flatMap(\.numbers))
        if case .card(let own) = talk { numbers.remove(own) }
        return numbers
    }
}

/// A card's number opens the card. An address was asked about by then. It's
/// a view of its own because every link of the chat is made anew with it.
struct OpensCards: ViewModifier {
    let talk: Talk
    @Environment(Whereabouts.self) private var whereabouts

    func body(content: Content) -> some View {
        content.environment(
            \.openURL,
            OpenURLAction { url in
                Self.open(url, from: talk, on: whereabouts) ? .handled : .systemAction
            })
    }

    /// Whether it's a card's number, which opens unless you're on that card.
    static func open(_ url: URL, from talk: Talk, on whereabouts: Whereabouts) -> Bool {
        guard let number = Ink.card(of: url) else { return false }
        if talk != .card(number) { whereabouts.push(.card(number)) }
        return true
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
