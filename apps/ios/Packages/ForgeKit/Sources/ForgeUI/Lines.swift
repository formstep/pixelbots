import ForgeStore
import SwiftUI

// What stands where a list would, or over it (docs/spec-ios.md §4.1 to §4.4).

/// A page's name, first on each tab's first screen. After "Board" stands
/// whose it is, as a menu when there are several to choose from.
struct PageName: View {
    struct Choice {
        let name: String
        let isChosen: Bool
        let choose: () -> Void
    }

    let tab: Tabs
    var of: String?
    var choices: [Choice] = []

    @Environment(\.measures) private var measures

    var body: some View {
        // On one line where they fit, else under each other.
        ViewThatFits(in: .horizontal) {
            HStack(alignment: .firstTextBaseline, spacing: Space.s) { parts }
            VStack(alignment: .leading, spacing: 0) { parts }
        }
        .padding(.top, Space.m)
        .padding(.bottom, Space.s)
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    @ViewBuilder private var parts: some View {
        Text(verbatim: tab.rawValue)
            .type(.title2)
            .foregroundStyle(Paint.text)
            .accessibilityAddTraits(.isHeader)
        if !choices.isEmpty {
            menu
        } else if let of {
            name(of)
        }
    }

    private func name(_ of: String) -> some View {
        Text(verbatim: of)
            .type(.title2Regular)
            .foregroundStyle(Paint.muted)
    }

    private var menu: some View {
        Menu {
            ForEach(Array(choices.enumerated()), id: \.offset) { _, choice in
                Toggle(isOn: Binding(get: { choice.isChosen }, set: { _ in choice.choose() })) {
                    Text(verbatim: choice.name)
                }
            }
        } label: {
            ProjectButton(name: of ?? choices.first { $0.isChosen }?.name ?? "")
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text(verbatim: "\(of ?? ""), other boards"))
    }
}

/// The project after "Board" when it opens the menu of boards: 44 to tap, in
/// the room of its line.
struct ProjectButton: View {
    let name: String

    @Environment(\.measures) private var measures

    var body: some View {
        let line = measures.title2.line
        let rise = measures.title2.size * Symbol.menu.rise
        HStack(alignment: .firstTextBaseline, spacing: Space.xs) {
            Text(verbatim: name)
                .type(.title2Regular)
            Symbol.menu.image
                .font(Symbol.menu.font(beside: .title2Regular, measures))
                .alignmentGuide(.firstTextBaseline) { $0[.firstTextBaseline] + rise }
        }
        .foregroundStyle(Paint.muted)
        .contentShape(.rect.inset(by: min(0, (line - Space.tap) / 2)))
    }
}

/// One sentence that says what would be here.
struct EmptyLine: View {
    let words: LocalizedStringKey

    init(_ words: LocalizedStringKey) {
        self.words = words
    }

    var body: some View {
        Text(words)
            .type(.body)
            .foregroundStyle(Paint.muted)
            .padding(.vertical, Space.m)
            .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// A read that failed: forged's own words, and another try. What was there
/// stays under it.
struct FailureLine: View {
    let words: String
    let retry: () -> Void

    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        let line = measures.subheadline.line
        HStack(alignment: .top, spacing: Space.m) {
            LeadSymbol(symbol: .failed, paint: .bad)
                .frame(height: line)
            if size.isAccessibilitySize {
                VStack(alignment: .leading, spacing: Space.m) {
                    said
                    tryAgain(minHeight: Space.tap)
                }
            } else {
                said
                // 44 to tap, in the room of one line.
                tryAgain().contentShape(.rect.inset(by: (line - Space.tap) / 2))
            }
        }
        .padding(.vertical, Space.m)
    }

    private var said: some View {
        Text(verbatim: words)
            .type(.subheadline)
            .foregroundStyle(Paint.text)
            .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func tryAgain(minHeight: CGFloat? = nil) -> some View {
        Button(action: retry) {
            Text("Try again")
                .type(.subheadlineSemibold)
                .foregroundStyle(Paint.text)
                .frame(minHeight: minHeight)
                .contentShape(.rect)
        }
        .buttonStyle(.plain)
    }
}

/// The line under the bar while the Mac isn't reached.
struct ReachLine: View {
    let reach: Reach
    let calendar: Calendar

    var body: some View {
        let words = reach.words(in: calendar)
        Row {
            LeadSymbol(symbol: Symbol(reach.kind), paint: .text)
        } main: {
            RowText(
                title: Text(verbatim: reach.head),
                second: words.isEmpty ? nil : SecondLine(.words(words)))
        } tail: {
        }
        .accessibilityElement(children: .combine)
    }
}

/// Three still rows of a list's own shape, once a first load takes long
/// enough to be seen. VoiceOver passes over them.
struct Skeleton: View {
    /// How long the list's place stays empty first.
    var pause: Duration = .milliseconds(400)
    @State private var isShown = false

    @Environment(\.measures) private var measures

    /// The two lines of each row, as shares of the width.
    private static let rows: [(CGFloat, CGFloat)] = [(0.34, 0.62), (0.44, 0.50), (0.28, 0.70)]

    var body: some View {
        VStack(spacing: 0) {
            ForEach(Self.rows, id: \.0) { first, second in
                Row {
                    Circle().padding(measures.lead / 20)
                } main: {
                    bar(first, 0.64).frame(height: measures.line)
                    bar(second, 0.6).frame(height: measures.subheadline.line)
                } tail: {
                }
            }
        }
        .foregroundStyle(Paint.raised)
        .opacity(isShown || pause == .zero ? 1 : 0)
        .animation(Motion.fade, value: isShown)
        .accessibilityHidden(true)
        .task {
            try? await Task.sleep(for: pause)
            isShown = !Task.isCancelled
        }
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
    /// What comes, goes, or takes another's place in a list.
    static let fade = Animation.easeInOut(duration: 0.2)
    /// The keyboard's own, for what changes with it. The system has no name
    /// for it: this is what a film of iOS 27.3 measures.
    static let keyboard = Animation.spring(duration: 0.27, bounce: 0)
}
