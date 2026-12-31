import ForgeText
import SwiftUI

/// The one line of every list: a lead, text, and what trails. At the
/// accessibility sizes what trails goes under the text, but for a mark
/// that says nothing alone: that stays at the end of the first line.
struct Row<Lead: View, Main: View, Tail: View>: View {
    var hasLead = true
    var tailIsAMark = false
    @ViewBuilder var lead: Lead
    @ViewBuilder var main: Main
    @ViewBuilder var tail: Tail

    @Environment(\.leadSize) private var leads
    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        let isUnder = size.isAccessibilitySize && !tailIsAMark
        let isLarge = size.isAccessibilitySize
        HStack(alignment: isLarge ? .top : .center, spacing: Space.m) {
            HStack(alignment: .top, spacing: Space.m) {
                if hasLead {
                    lead.frame(width: leads.width)
                }
                VStack(alignment: .leading, spacing: Space.xs) {
                    main
                    if isUnder {
                        tail
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            if !isUnder {
                tail.frame(minHeight: isLarge ? measures.line : nil)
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

/// `caret-right`, only where rows that open something stand beside one
/// that doesn't. At the accessibility sizes it goes.
struct Opens: View {
    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        if !size.isAccessibilitySize {
            Symbol.opens.drawn(beside: .subheadline, measures)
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

    @Environment(\.leadSize) private var leads
    @Environment(\.measures) private var measures

    var body: some View {
        symbol.drawn(min(leads.width, measures.leadSize * symbol.leadShare))
            .foregroundStyle(paint)
            .fixedSize()
            .frame(width: leads.width, height: measures.line)
            .accessibilityHidden(true)
    }
}

/// Names a part of a list: a column of a project's cards with its count, a
/// group of Activity, a project on a bot's page.
struct SectionLabel: View {
    let name: String
    /// Whether it's the first thing under the page's name.
    var isFirst = false

    @Environment(\.isDesk) private var isDesk

    var body: some View {
        Text(verbatim: name)
            .type(isDesk ? .headline : .body)
            .foregroundStyle(isDesk ? Paint.text : .muted)
            .padding(.top, isFirst ? isDesk ? 0 : Space.m : isDesk ? Space.xxxl : Space.xxl)
            .padding(.bottom, isDesk ? Space.s : Space.xs)
            .accessibilityAddTraits(.isHeader)
    }
}

/// "Show all 37", "12 more", where the rows' text starts.
struct ShowMore: View {
    let words: String
    /// Whether the rows over it have a lead.
    var hasLead = true

    @Environment(\.leadSize) private var leads
    @Environment(\.isDesk) private var isDesk

    var body: some View {
        Text(verbatim: words)
            .type(.subheadline)
            .foregroundStyle(Paint.muted)
            .padding(.leading, hasLead ? leads.width + Space.m : 0)
            .padding(.vertical, isDesk ? Space.xs : 0)
            .frame(maxWidth: .infinity, minHeight: isDesk ? nil : Space.tap, alignment: .leading)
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

/// Something new in a chat. It isn't the accent: it doesn't wait for you.
struct Unread: View {
    var body: some View {
        Circle()
            .fill(Paint.text)
            .frame(width: Fixed.unread, height: Fixed.unread)
    }
}
