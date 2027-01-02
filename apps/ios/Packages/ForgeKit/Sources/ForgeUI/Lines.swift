import ForgeStore
import ForgeText
import SwiftUI

// What stands where a list would, or over it (docs/spec-ios.md §4.1 to §4.4).

/// A page's name, first on the first screens of the three tabs, which have no
/// words themselves.
struct PageName: View {
    let tab: Tabs

    @Environment(\.isDesk) private var isDesk

    init(_ tab: Tabs) {
        self.tab = tab
    }

    var body: some View {
        // The Mac app's window says it over the page.
        if isDesk {
            Color.clear.frame(height: Space.s)
        } else {
            Text(tab.name)
                .type(.title2)
                .foregroundStyle(Paint.text)
                .accessibilityAddTraits(.isHeader)
                .padding(.top, Space.m)
                .padding(.bottom, Space.s)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
    }
}

/// One sentence that says what would be here.
struct EmptyLine: View {
    let words: LocalizedStringKey

    @Environment(\.isDesk) private var isDesk

    init(_ words: LocalizedStringKey) {
        self.words = words
    }

    var body: some View {
        Text(words)
            .type(.body)
            .foregroundStyle(Paint.muted)
            // In the Mac app it stands where the first row would.
            .padding(.vertical, isDesk ? 0 : Space.m)
            .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// A whole section with no entries after a successful read.
struct EmptyGuidance: View {
    let title: LocalizedStringKey
    let next: LocalizedStringKey

    var body: some View {
        VStack(alignment: .leading, spacing: Space.xs) {
            Text(title).type(.headline).foregroundStyle(Paint.text).accessibilityAddTraits(.isHeader)
            Text(next).type(.body).foregroundStyle(Paint.muted)
        }
        .fixedSize(horizontal: false, vertical: true)
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    static let project = EmptyGuidance(
        title: "No cards yet", next: "Describe the first task for this project in the message field below.")
    static let results = EmptyGuidance(
        title: "No results yet", next: "Accepted results appear here when a pixelbot finishes a card.")
}

/// A read that failed: forged's own words, and another try. What was there
/// stays under it.
struct FailureLine: View {
    let words: String
    /// Whether a command in them stands between backticks.
    var isCoded = false
    var retryLabel: LocalizedStringKey = "Try again"
    /// None where trying again can't help.
    var retry: (() -> Void)?

    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var size
    @Environment(\.device) private var device
    @Environment(\.isDesk) private var isDesk

    var body: some View {
        let line = measures.subheadline.line
        HStack(alignment: .top, spacing: isDesk ? Space.s : Space.m) {
            if isDesk {
                // Where the words of the page begin, and not in a lead's middle.
                Symbol.failed.drawn(measures.leadSize * Fixed.skeletonLead)
                    .foregroundStyle(Paint.failed)
                    .frame(height: line)
                    .accessibilityHidden(true)
            } else {
                LeadSymbol(symbol: .failed, paint: .failed)
                    .frame(height: line)
            }
            if size.isAccessibilitySize {
                VStack(alignment: .leading, spacing: Space.m) {
                    said
                    if let retry { tryAgain(retry, minHeight: Space.tap) }
                }
            } else {
                said
                // 44 to tap, in the room of one line.
                if let retry {
                    tryAgain(retry).contentShape(.rect.inset(by: (line - Space.tap) / 2))
                }
            }
        }
        .padding(.vertical, Space.m)
    }

    private var said: some View {
        let words = device.said(failure: words)
        return (isCoded ? Text.coded(words, measures, in: .subheadline) : Text(verbatim: words))
            .type(.subheadline)
            .foregroundStyle(Paint.text)
            .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func tryAgain(_ retry: @escaping () -> Void, minHeight: CGFloat? = nil) -> some View {
        Button(action: retry) {
            Text("Try again")
                .type(.subheadlineSemibold)
                .foregroundStyle(Paint.text)
                .frame(minHeight: minHeight)
                .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .hovered()
        .accessibilityLabel(retryLabel)
    }
}

/// The line under the bar while the Mac isn't reached.
struct ReachLine: View {
    let reach: Reach
    let calendar: Calendar
    /// Whether a button beside it starts Forge.
    var canStart = false

    @Environment(\.device) private var device
    @Environment(\.isDesk) private var isDesk
    @Environment(\.measures) private var measures

    #if os(macOS)
    @Environment(\.isDogfoodWindow) private var isDogfood
    #endif

    private var guidance: String {
        #if os(macOS)
        if isDogfood, device == .here, reach.kind == .macAway {
            let age = reach.words(in: calendar, on: device, canStart: true)
            let command = "Run \(Dogfood.startCommand) in the Pixelbots repository to reconnect."
            return age.isEmpty ? command : "\(command) \(age)"
        }
        #endif
        return reach.words(in: calendar, on: device, canStart: canStart)
    }

    var body: some View {
        let words = guidance
        let text = RowText(
            title: Text(verbatim: reach.head(on: device)),
            second: words.isEmpty ? nil : SecondLine(.words(words)))
        Group {
            if isDesk {
                HStack(alignment: .firstTextBaseline, spacing: Space.s) {
                    Symbol(reach.kind).drawn(beside: .body, measures).foregroundStyle(Paint.text)
                    VStack(alignment: .leading, spacing: Space.xs) { text }
                }
                .padding(.vertical, Space.s)
            } else {
                Row {
                    LeadSymbol(symbol: Symbol(reach.kind), paint: .text)
                } main: {
                    text
                } tail: {
                }
            }
        }
        .accessibilityElement(children: .combine)
    }
}

extension EnvironmentValues {
    /// How long a list's place stays empty before the skeleton shows.
    @Entry var skeletonPause = Duration.milliseconds(400)
}

/// Says when a load takes long enough to be seen.
private struct Lateness: ViewModifier {
    let isLoading: Bool
    @Binding var isLate: Bool

    @Environment(\.skeletonPause) private var pause

    func body(content: Content) -> some View {
        content.task(id: isLoading) {
            // This also runs when a page comes back: one that still loads
            // stays late.
            guard isLoading else {
                isLate = false
                return
            }
            try? await Task.sleep(for: pause)
            if !Task.isCancelled { isLate = true }
        }
    }
}

extension View {
    /// Sets `isLate` once `isLoading` has held for the skeleton's pause.
    func late(_ isLate: Binding<Bool>, while isLoading: Bool) -> some View {
        modifier(Lateness(isLoading: isLoading, isLate: isLate))
    }
}

/// A skeleton that stands by itself, and waits by itself.
struct Skeleton: View {
    /// Whether the rows it stands for have a lead.
    var hasLead = true

    @State private var isLate = false

    var body: some View {
        SkeletonRows(hasLead: hasLead, isShown: isLate)
            .late($isLate, while: true)
    }
}

/// Three still rows of a list's own shape, once a first load takes long
/// enough to be seen. VoiceOver passes over them.
struct SkeletonRows: View {
    let hasLead: Bool
    let isShown: Bool

    @Environment(\.leadSize) private var leads
    @Environment(\.measures) private var measures

    /// The two lines of each row, as shares of the width.
    private static let rows: [(CGFloat, CGFloat)] = [(0.34, 0.62), (0.44, 0.50), (0.28, 0.70)]

    var body: some View {
        VStack(spacing: 0) {
            ForEach(Self.rows, id: \.0) { first, second in
                Row(hasLead: hasLead) {
                    RoundedRectangle(cornerRadius: Fixed.skeletonCorner)
                        .frame(height: leads.width * Fixed.skeletonLead)
                        .padding(.top, Space.xs)
                } main: {
                    bar(first, 0.64).frame(height: measures.line)
                    bar(second, 0.6).frame(height: measures.subheadline.line)
                } tail: {
                }
            }
        }
        .foregroundStyle(Paint.raised)
        .opacity(isShown ? 1 : 0)
        .animation(Motion.fade, value: isShown)
        .accessibilityHidden(true)
    }

    private func bar(_ width: CGFloat, _ height: CGFloat) -> some View {
        GeometryReader { space in
            Capsule()
                .frame(width: space.size.width * width, height: space.size.height * height)
                .frame(maxHeight: .infinity)
        }
    }
}

enum Motion {
    static let tabTime: TimeInterval = 0.24
    static let tabLift: CGFloat = 0.08
    /// What comes, goes, or takes another's place in a list.
    static let fade = Animation.easeInOut(duration: fadeTime)
    /// The same in seconds, for a window, which SwiftUI doesn't fade.
    static let fadeTime: TimeInterval = 0.2
    /// The keyboard's own, for what changes with it. The system has no name
    /// for it: this is what a film of iOS 27.3 measures.
    static let keyboard = Animation.spring(duration: 0.27, bounce: 0)
    /// What a bot's face does, one thing after the other: little, and seldom. While its bot works it does so more often.
    static let awake: [(Creature.Moment, TimeInterval)] = [
        (.still, 4.6), (.shut, 0.15), (.still, 6.2), (.shut, 0.15), (.still, 3.1), (.right, 0.9),
        (.still, 5.4), (.shut, 0.15), (.still, 2.7), (.ear, 0.18),
    ]
    static let atWork: [(Creature.Moment, TimeInterval)] = [
        (.still, 1.9), (.left, 0.8), (.still, 1.4), (.shut, 0.15), (.still, 1.7), (.mouth, 0.35),
        (.still, 0.3), (.mouth, 0.35), (.still, 1.6), (.right, 0.8), (.still, 0.9), (.ear, 0.18),
        (.still, 0.25), (.ear, 0.18), (.still, 1.2), (.shut, 0.15),
    ]
    /// How far one does it from the next.
    static let apart: TimeInterval = 1.37
    static let late: TimeInterval = 0.002
    /// Where the tiles of what's worked on are, and for how long: one slides
    /// on in an eighth of a second, and all of them rest before the next.
    static let tiles: [(Int, TimeInterval)] = (0..<PixelMark.steps).map {
        ($0, $0.isMultiple(of: PixelMark.slide) ? 0.28 : 0.04)
    }
    /// How long a measured height must stand still before it counts.
    static let layout = Duration.milliseconds(100)
    /// How often what the camera sees is looked at again.
    static let scan = Duration.milliseconds(200)
}
