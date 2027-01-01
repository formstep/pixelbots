import ForgeStore
import ForgeText
import SwiftUI

/// On an address that stands for itself, which is to be hit like a button.
enum Bare: AttributedStringKey {
    typealias Value = URL
    static let name = "forge.bare"
}

/// A link's address, where the text is laid out.
private struct LinkMark: TextAttribute {
    let url: URL
}

extension AttributedString {
    /// The addresses it opens, in order.
    var addresses: [URL] {
        var found: Set<URL> = []
        return runs.compactMap(\.link).filter {
            !MessageDestination.isInternal($0) && Ink.card(of: $0) == nil && found.insert($0).inserted
        }
    }
}

extension Text {
    /// `words`, with each link marked where it's laid out.
    @MainActor
    init(tapping words: AttributedString, marks: MessageMarks? = nil) {
        guard words.runs.contains(where: { $0.link != nil }) else {
            self.init(words)
            return
        }
        let parts = words.runs[\.link].map { url, range in
            var part = Text(AttributedString(words[range]))
            guard let url else { return part }
            if let mark = marks?.icon(for: url) {
                part = Text("\(mark)\u{202f}\(part)")
            }
            return part.customAttribute(LinkMark(url: url))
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

/// Where a link stands in a text, and what a tap there does.
struct LinkArea {
    let url: URL
    let at: Anchor<CGRect>
    let open: OpenURLAction
}

struct LinkAreas: PreferenceKey {
    static let defaultValue: [LinkArea] = []

    static func reduce(value: inout [LinkArea], nextValue: () -> [LinkArea]) {
        value += nextValue()
    }
}

extension View {
    /// Says where the links of this text can be hit, for `hitsLinks` around
    /// it. A bare address on a line of its own is as high to hit as a button.
    /// In the Mac app a link is the system's to click.
    @ViewBuilder
    func reached(_ words: AttributedString, isDesk: Bool) -> some View {
        if isDesk || !words.runs.contains(where: { $0.link != nil }) {
            self
        } else {
            frame(minHeight: words.runs.contains { $0[Bare.self] != nil } ? Space.tap : nil)
                .overlayPreferenceValue(Text.LayoutKey.self) { SaysLinkAreas(layouts: $0) }
        }
    }

    /// Takes the taps on the links of the lines in it, over all of them: a
    /// line whose words can be selected takes those up to 16 points over
    /// itself, so half of a link right over it would do nothing.
    func hitsLinks() -> some View {
        overlayPreferenceValue(LinkAreas.self) { areas in
            if !areas.isEmpty {
                GeometryReader { room in
                    ForEach(Array(areas.enumerated()), id: \.offset) { _, area in
                        let rect = room[area.at]
                        Color.clear
                            .contentShape(.rect)
                            .onTapGesture { area.open(area.url) }
                            .frame(width: rect.width, height: rect.height)
                            .position(x: rect.midX, y: rect.midY)
                    }
                }
                .accessibilityHidden(true)
            }
        }
    }
}

private struct SaysLinkAreas: View {
    let layouts: Text.LayoutKey.Value

    @Environment(\.openURL) private var openURL

    var body: some View {
        GeometryReader { room in
            let bounds = CGRect(origin: .zero, size: room.size)
            ForEach(Array(LinkLine.all(layouts, room).enumerated()), id: \.offset) { _, line in
                let rect = line.reach(in: bounds)
                Color.clear
                    .frame(width: rect.width, height: rect.height)
                    .anchorPreference(key: LinkAreas.self, value: .bounds) {
                        [LinkArea(url: line.url, at: $0, open: openURL)]
                    }
                    .position(x: rect.midX, y: rect.midY)
            }
        }
        // Not hidden from VoiceOver, which hears nothing of these: hidden, on
        // a Mac the whole line would be.
        .allowsHitTesting(false)
    }
}

/// Where a line of a link stands in its text.
struct LinkLine {
    let url: URL
    let rect: CGRect
    /// Where the line of text over it ends, and the one under it begins.
    let over: CGFloat?
    let under: CGFloat?

    /// Where a tap opens it: up to halfway to its text's other lines, and as
    /// far as `bounds`, its text's own room, where there's none.
    func reach(in bounds: CGRect) -> CGRect {
        let top = over.map { ($0 + rect.minY) / 2 } ?? min(bounds.minY, rect.minY)
        let end = under.map { ($0 + rect.maxY) / 2 } ?? max(bounds.maxY, rect.maxY)
        return CGRect(x: rect.minX, y: top, width: rect.width, height: end - top)
    }

    static func all(_ layouts: Text.LayoutKey.Value, _ room: GeometryProxy) -> [LinkLine] {
        layouts.flatMap { anchored in
            let origin = room[anchored.origin]
            let lines = anchored.layout.map {
                $0.typographicBounds.rect.offsetBy(dx: origin.x, dy: origin.y)
            }
            return anchored.layout.enumerated().flatMap { at, line in
                line.compactMap { run -> LinkLine? in
                    guard let mark = run[LinkMark.self] else { return nil }
                    let wide = run.typographicBounds.rect
                    let rect = CGRect(
                        x: wide.minX + origin.x, y: lines[at].minY, width: wide.width,
                        height: lines[at].height)
                    return LinkLine(
                        url: mark.url, rect: rect, over: at > 0 ? lines[at - 1].maxY : nil,
                        under: at + 1 < lines.count ? lines[at + 1].minY : nil)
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
    @Environment(Whereabouts.self) private var whereabouts
    @Environment(\.messageNames) private var names

    func body(content: Content) -> some View {
        content.environment(
            \.openURL,
            OpenURLAction { url in
                if MessageDestination.isInternal(url) {
                    if let target = names?.destination(for: url) { whereabouts.follow(target) }
                    return .handled
                }
                return Self.open(url, on: whereabouts) ? .handled : .systemAction
            })
    }

    /// Whether it's a card's number, which opens.
    static func open(_ url: URL, on whereabouts: Whereabouts) -> Bool {
        guard let number = Ink.card(of: url) else { return false }
        whereabouts.push(.card(number))
        return true
    }
}

/// Asks before an address in it is opened, with the whole address, by what
/// was tapped (docs/spec-ios.md §8.6). VoiceOver says so, and has each
/// address as an action.
struct AsksToOpen: ViewModifier {
    let addresses: [URL]

    static func question(_ url: URL) -> String { "Open \(url.absoluteString)?" }

    /// The same for the system's question, which takes no style of ours and
    /// puts a hyphen where a word breaks: one that isn't in the address you
    /// decide by. With a break allowed after each character it puts none.
    static func shown(_ url: URL) -> String {
        "Open \(url.absoluteString.map(String.init).joined(separator: "\u{200B}"))?"
    }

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
                    if Ink.card(of: url) == nil && !MessageDestination.isInternal(url) { asked = url } else { openURL(url) }
                    return .handled
                }
            )
            .confirmationDialog(
                Text(verbatim: asked.map(Self.shown) ?? ""),
                isPresented: Binding(get: { asked != nil }, set: { if !$0 { asked = nil } }),
                titleVisibility: .visible, presenting: asked
            ) { url in
                Button("Open in Safari") { openURL(url) }
                Button("Cancel", role: .cancel) {}
            }
    }
}
