import ForgeStore
import SwiftUI

// What stands where a list would, or over it (docs/spec-ios.md §4.1 to §4.4).

/// One sentence that says what would be here.
struct EmptyLine: View {
    let words: Text

    init(_ words: LocalizedStringKey) {
        self.words = Text(words)
    }

    init(_ words: Text) {
        self.words = words
    }

    var body: some View {
        words
            .font(Typeface.body)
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

    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        let stacks = size.isAccessibilitySize
        let layout =
            stacks
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 0))
            : AnyLayout(HStackLayout(alignment: .firstTextBaseline, spacing: Space.m))
        layout {
            HStack(alignment: .firstTextBaseline, spacing: Space.m) {
                Symbol.failed.image
                    .foregroundStyle(Paint.bad)
                    .accessibilityHidden(true)
                Text(verbatim: words)
                    .foregroundStyle(Paint.text)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
            Button(action: retry) {
                Text("Try again")
                    .font(Typeface.textButton)
                    .foregroundStyle(Paint.text)
                    .frame(minHeight: stacks ? Space.tap : nil)
                    .contentShape(.rect.inset(by: -Space.m))
            }
            .buttonStyle(.plain)
        }
        .font(Typeface.subheadline)
        .padding(.vertical, Space.m)
    }
}

/// The line under the bar while the Mac isn't reached.
struct ReachLine: View {
    let reach: Reach
    let calendar: Calendar

    @Environment(\.measures) private var measures

    var body: some View {
        HStack(alignment: .top, spacing: Space.m) {
            LeadSymbol(symbol: Symbol(reach.kind), paint: .text)
                .frame(width: measures.lead)
            VStack(alignment: .leading, spacing: 0) {
                Text(verbatim: reach.head)
                    .fontWeight(.semibold)
                    .foregroundStyle(Paint.text)
                let words = reach.words(in: calendar)
                if !words.isEmpty {
                    Text(verbatim: words)
                        .foregroundStyle(Paint.muted)
                }
            }
            .font(Typeface.subheadline)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(.top, Space.xs)
        .padding(.bottom, Space.m)
        .overlay(alignment: .bottom) {
            Hairline().padding(.horizontal, -Space.margin)
        }
        .padding(.bottom, Space.xs)
        .accessibilityElement(children: .combine)
    }
}

/// Three still rows of a list's own shape, once a first load takes long
/// enough to be seen.
struct Skeleton: View {
    var hasLead = true
    @State private var isShown = false

    @Environment(\.measures) private var measures

    private static let pause: Duration = .milliseconds(400)
    /// The two lines of each row, as shares of the width.
    private static let rows: [(CGFloat, CGFloat)] = [(0.34, 0.62), (0.44, 0.50), (0.28, 0.70)]

    var body: some View {
        VStack(spacing: 0) {
            ForEach(Self.rows, id: \.0) { first, second in
                HStack(spacing: Space.m) {
                    if hasLead {
                        Circle()
                            .frame(width: Space.xxl, height: Space.xxl)
                            .frame(width: measures.lead)
                    }
                    VStack(alignment: .leading, spacing: Space.s) {
                        bar(first)
                        bar(second)
                    }
                }
                .frame(minHeight: Space.row)
            }
        }
        .foregroundStyle(Paint.raised)
        .opacity(isShown ? 1 : 0)
        .accessibilityElement()
        .accessibilityLabel("Loading")
        .task {
            try? await Task.sleep(for: Self.pause)
            isShown = !Task.isCancelled
        }
    }

    private func bar(_ share: CGFloat) -> some View {
        GeometryReader { space in
            Capsule().frame(width: space.size.width * share)
        }
        .frame(height: Space.m)
    }
}
