#if os(macOS)
import ForgeStore
import ForgeText
import SwiftUI

/// What a page is about, at its top: a bot's face where it's one's, the name,
/// and a line on it.
struct DeskPageHead<Under: View>: View {
    let title: String
    var card: Int?
    var look: Look?
    var works = false
    var hasFace = false
    var menu: DeskBotMenu?
    @ViewBuilder let under: Under

    var body: some View {
        HStack(alignment: .top, spacing: Space.xl) {
            if hasFace {
                FaceView(look: look, pixel: Pixel.page, works: works, isAwake: true)
            }
            VStack(alignment: .leading, spacing: Space.xs) {
                HStack(spacing: Space.m) {
                    InlineCardTitle(title: held(title), number: card)
                        .type(.title1)
                        .foregroundStyle(Paint.text)
                        .textSelection(.enabled)
                        .accessibilityAddTraits(.isHeader)
                        .opensInlineCard()
                    menu
                }
                under
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.bottom, Space.xxl)
    }
}

/// What's chosen, in the label of what opens the others.
struct DeskChoiceLabel: View {
    let words: String

    var body: some View {
        HStack(spacing: Space.s) {
            Text(verbatim: words)
            Symbol.choices.drawn(Desk.icon)
                .foregroundStyle(Paint.muted)
        }
        .contentShape(.rect)
    }
}

/// Rows under each other with a line between two of them, and none after the
/// last.
struct Ruled<Rows: View>: View {
    /// How far in the line begins: where the rows' words do.
    var from: CGFloat = 0
    @ViewBuilder let rows: Rows

    /// One of the screen's own, or a coarse screen shows some lines and not
    /// others.
    @Environment(\.pixelLength) private var hair

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Group(subviews: rows) { rows in
                ForEach(rows) { row in
                    if row.id != rows.first?.id {
                        Rectangle().fill(Paint.raised).frame(height: hair).padding(.leading, from)
                    }
                    row
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// A row that opens what's under it, and closes it again.
struct DeskFold<Content: View>: View {
    let name: String
    /// What it is, in a line of its own.
    let about: String?
    @ViewBuilder let content: Content

    @State private var isOpen = false

    init(_ name: String, about: String? = nil, @ViewBuilder content: () -> Content) {
        (self.name, self.about, self.content) = (name, about, content())
    }

    var body: some View {
        Button { isOpen.toggle() } label: {
            HStack(alignment: .firstTextBaseline, spacing: Space.s) {
                (isOpen ? Symbol.menu : .opens).drawn(Desk.icon).baselineOffset(-Space.xs)
                    .foregroundStyle(Paint.muted)
                    .accessibilityHidden(true)
                VStack(alignment: .leading, spacing: Space.xs) {
                    Text(verbatim: inALine(name)).type(.callout).foregroundStyle(Paint.text)
                    if let about {
                        Text(verbatim: flowing(about)).type(.footnote).foregroundStyle(Paint.muted)
                            .multilineTextAlignment(.leading)
                    }
                }
                Spacer(minLength: 0)
            }
        }
        .buttonStyle(DeskRowStyle(hangs: true))
        .accessibilityValue(isOpen ? "open" : "closed")
        if isOpen { content }
    }
}

/// What was read; until then why it wasn't, with another try, or rows without
/// words once it takes long enough to be seen.
struct DeskLoaded<Value: Sendable, Content: View>: View {
    let read: Loaded<Value>
    /// How far in the words of its rows begin.
    let from: CGFloat
    let retry: () -> Void
    @ViewBuilder let content: (Value) -> Content

    @Environment(\.reached) private var reached

    init(
        _ read: Loaded<Value>, from: CGFloat = 0, retry: @escaping () -> Void,
        @ViewBuilder content: @escaping (Value) -> Content
    ) {
        (self.read, self.from, self.retry, self.content) = (read, from, retry, content)
    }

    var body: some View {
        if let problem = read.problem {
            FailureLine(words: flowing(problem), retry: retry).padding(.horizontal, from)
        }
        if let value = read.value {
            content(value)
        } else if read.problem == nil, reached == nil {
            Skeleton(hasLead: false).padding(.horizontal, from)
        }
    }
}

/// Why the Mac isn't reached, which every page's head says.
struct Reached {
    let reach: Reach
    let session: Session
}

extension EnvironmentValues {
    /// None while it is reached.
    @Entry var reached: Reached?
}
#endif
