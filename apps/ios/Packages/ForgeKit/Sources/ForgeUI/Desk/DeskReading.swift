#if os(macOS)
import ForgeText
import ForgeWire
import SwiftUI

/// A list and what's chosen in it, side by side: how what waits, documents
/// and files are read. Each scrolls by itself.
struct DeskReading<Items: View, Shown: View>: View {
    /// Whether there's nothing to list, and what's said then in place of both.
    var isEmpty = false
    let empty: LocalizedStringKey
    /// Only the loaded file reader writes from here, not its list.
    var writer: Writer?
    var hint: Hint?
    @ViewBuilder let list: Items
    @ViewBuilder let shown: Shown

    @State private var wide = Desk.asks

    var body: some View {
        HStack(alignment: .top, spacing: 0) {
            if !isEmpty {
                ScrollView {
                    VStack(alignment: .leading, spacing: Desk.divide) { list }
                        // The words of its rows begin where the page's name does.
                        .padding(.leading, Space.l - Desk.halo)
                        .padding(.trailing, Space.s)
                        .padding(.bottom, Space.xl)
                }
                .frame(width: wide)
            }
            if let writer {
                reader.docked(hint, writer)
            } else {
                reader
            }
        }
        .scrollIndicators(.never)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .onGeometryChange(for: CGFloat.self) {
            min(Desk.asks, max(Desk.lane, $0.size.width * Desk.asksShare))
        } action: { wide = $0 }
        .background(Paint.canvas)
    }

    private var reader: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) {
                if isEmpty { EmptyLine(empty) } else { shown }
            }
            .padding(.horizontal, Space.margin)
            .padding(.bottom, Space.xxxl)
            .frame(maxWidth: Desk.page, alignment: .leading)
            // Beside its list, however wide the window is.
            .frame(maxWidth: .infinity, alignment: isEmpty ? .center : .leading)
        }
    }
}

/// The name of a group in the list.
struct DeskGroupName: View {
    let words: String

    var body: some View {
        Text(verbatim: words)
            .type(.caption)
            .foregroundStyle(Paint.muted)
            .padding(.horizontal, Desk.halo)
            .padding(.top, Space.l)
            .padding(.bottom, Space.xs)
            .accessibilityAddTraits(.isHeader)
    }
}

/// A row of the list: what it is, and under it who made it and when.
struct DeskReadingRow: View {
    let title: String
    /// What kind of thing it is.
    var symbol: Symbol?
    var under: String?
    var card: Int?
    var by: Look?
    let isChosen: Bool
    let choose: () -> Void

    var body: some View {
        if let card {
            DeskRowGround(isChosen: isChosen) {
                HStack(alignment: .firstTextBaseline, spacing: Space.s) {
                    CardNumberLink(number: card).type(.callout)
                    Button(action: choose) {
                        words.frame(maxWidth: .infinity, alignment: .leading).contentShape(.rect)
                    }
                    .buttonStyle(.plain)
                    .accessibilityAddTraits(isChosen ? .isSelected : [])
                }
            }
        } else {
            regularRow
        }
    }

    private var regularRow: some View {
        Button(action: choose) {
            HStack(alignment: .firstTextBaseline, spacing: Space.s) {
                if let symbol {
                    symbol.drawn(Desk.icon).baselineOffset(-Space.xs)
                        .foregroundStyle(isChosen ? Paint.text : .muted)
                        .frame(width: Desk.tile)
                }
                words
            }
        }
        .buttonStyle(DeskRowStyle(isChosen: isChosen))
        .accessibilityAddTraits(isChosen ? .isSelected : [])
    }

    private var words: some View {
        VStack(alignment: .leading, spacing: Space.xs) {
            Text(verbatim: title)
                .type(.callout)
                .foregroundStyle(Paint.text)
                .lineLimit(2)
                .multilineTextAlignment(.leading)
            if let under {
                HStack(spacing: Space.s) {
                    if by != nil { FaceView(look: by, pixel: Pixel.name) }
                    Text(verbatim: under).lineLimit(2).multilineTextAlignment(.leading)
                }
                .type(.footnote)
                .foregroundStyle(Paint.muted)
            }
        }
    }
}

/// A text, whole: its Markdown, or as it is in the colors of its language.
/// Only the parts in view are laid out.
struct DeskText: View {
    let text: String
    /// Its name says what it is: `prices.csv`.
    let name: String

    var body: some View {
        let reading = Reading(isMarkdown ? text.unwrapped : Self.fenced(text, as: kind))
        ForEach(reading.parts.indices.map { Place(text: text, at: $0) }, id: \.self) { place in
            MarkdownPiece(reading: reading, parts: place.at..<(place.at + 1))
        }
    }

    /// A part belongs to its text. Under its number alone, the lazy page kept
    /// the first parts of the text read before and drew the two as one.
    private struct Place: Hashable {
        let text: String
        let at: Int
    }

    private var kind: String { name.split(separator: ".").last.map(String.init) ?? "" }
    private var isMarkdown: Bool { ["md", "markdown", "txt"].contains(kind.lowercased()) }

    /// As a block of code, whose fence is longer than any in it.
    private static func fenced(_ text: String, as kind: String) -> String {
        let longest = text.split { $0 != "`" }.map(\.count).max() ?? 0
        let fence = String(repeating: "`", count: max(3, longest + 1))
        return "\(fence)\(kind)\n\(text)\n\(fence)"
    }
}

/// What a bot read outside may have found its way into this.
struct DeskOutside: View {
    var body: some View {
        Label {
            Text("Written after reading something from outside. Check it before you rely on it.")
        } icon: {
            Symbol.warns.drawn(Desk.icon)
        }
        .type(.footnote)
        .foregroundStyle(Paint.text)
        .padding(.bottom, Space.m)
    }
}
#endif
