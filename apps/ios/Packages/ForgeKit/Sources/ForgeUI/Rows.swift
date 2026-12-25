import ForgeText
import SwiftUI

/// The one line of every list: a lead, text, and what trails. At the
/// accessibility sizes what trails goes under the text.
struct Row<Lead: View, Main: View, Tail: View>: View {
    var hasLead = true
    @ViewBuilder var lead: Lead
    @ViewBuilder var main: Main
    @ViewBuilder var tail: Tail

    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        HStack(spacing: Space.m) {
            HStack(alignment: .top, spacing: Space.m) {
                if hasLead {
                    lead.frame(width: measures.lead, height: measures.line)
                }
                VStack(alignment: .leading, spacing: Space.xs) {
                    main
                    if size.isAccessibilitySize {
                        tail
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            if !size.isAccessibilitySize {
                tail
            }
        }
        .padding(.vertical, Space.m)
        .contentShape(.rect)
    }
}

/// A row's text: its first line, and what's under it.
struct RowText: View {
    let title: Text
    var second: SecondLine?
    /// Lines the title is cut to, where the row opens the whole of it.
    var titleLines: Int?
    var secondLines: Int?
    /// The same at the accessibility sizes, where nothing else is cut.
    var secondLargeLines: Int?

    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        title
            .type(.body)
            .foregroundStyle(Paint.text)
            .lineLimit(size.isAccessibilitySize ? nil : titleLines)
        if let second {
            SecondLineView(line: second)
                .lineLimit(size.isAccessibilitySize ? secondLargeLines : secondLines)
        }
    }
}

/// `chevron.right`, only where rows that open something stand beside one
/// that doesn't. At the accessibility sizes it goes.
struct Opens: View {
    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        if !size.isAccessibilitySize {
            Symbol.opens.image
                .font(Symbol.opens.font(beside: .subheadline, measures))
                .foregroundStyle(Paint.muted)
                .opacity(Fixed.opens)
                .accessibilityHidden(true)
        }
    }
}

/// One symbol in a row's lead.
struct LeadSymbol: View {
    let symbol: Symbol
    var paint = Paint.muted

    /// Against a spark's character. The mockups' 0.66 is a box with room
    /// around the drawing; a symbol's own size has none.
    private static let share: CGFloat = 0.5

    @Environment(\.measures) private var measures

    var body: some View {
        symbol.image
            // They share a column with bold sparks.
            .font(.system(size: measures.leadSize * Self.share, weight: .semibold))
            .foregroundStyle(paint)
            .frame(width: measures.lead, height: measures.line)
            .accessibilityHidden(true)
    }
}

/// Names a part of a list: a column of a project's cards with its count, a
/// group of the factory's page.
struct SectionLabel: View {
    let name: String
    /// Whether it's the first thing under the page's name.
    var isFirst = false

    var body: some View {
        Text(verbatim: name)
            .type(.body)
            .foregroundStyle(Paint.muted)
            .padding(.top, isFirst ? Space.m : Space.xxl)
            .padding(.bottom, Space.xs)
            .accessibilityAddTraits(.isHeader)
    }
}

/// "Show all 37", "12 more", where the rows' text starts.
struct ShowMore: View {
    let words: String

    @Environment(\.measures) private var measures

    var body: some View {
        Text(verbatim: words)
            .type(.subheadline)
            .foregroundStyle(Paint.muted)
            .padding(.leading, measures.lead + Space.m)
            .frame(maxWidth: .infinity, minHeight: Space.tap, alignment: .leading)
            .contentShape(.rect)
    }
}

extension Text {
    /// `#62 Export button`, its number muted.
    static func numbered(_ number: Int?, _ title: String) -> Text {
        let title = Text(verbatim: held(title))
        guard let number else { return title }
        return Text("\(Text(verbatim: "#\(number)").foregroundStyle(Paint.muted)) \(title)")
    }
}
