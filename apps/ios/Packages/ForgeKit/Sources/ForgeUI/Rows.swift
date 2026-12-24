import ForgeText
import SwiftUI

/// A list's line: a lead, up to two lines of text, and what trails. At the
/// accessibility sizes what trails goes under the text.
struct Row<Lead: View, Main: View, Tail: View>: View {
    var hasLead = true
    var isLast = false
    /// The least height: a row's, or a tap's for one line.
    var height = Space.row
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
                VStack(alignment: .leading, spacing: 0) {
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
        .padding(.vertical, Space.s)
        .frame(minHeight: height, alignment: .top)
        .overlay(alignment: .bottom) {
            if !isLast {
                Hairline()
                    .padding(.leading, hasLead ? measures.lead + Space.m : 0)
                    .padding(.trailing, -Space.margin)
            }
        }
        .contentShape(.rect)
    }
}

struct Hairline: View {
    var body: some View {
        Rectangle()
            .fill(Paint.rule)
            .frame(height: Space.hair)
    }
}

/// `chevron.right`, on a row that opens something and doesn't say so
/// otherwise. At the accessibility sizes it goes.
struct Opens: View {
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        if !size.isAccessibilitySize {
            Symbol.opens.image
                .font(Typeface.subheadline.scaled(by: Symbol.opens.share))
                .foregroundStyle(Paint.muted)
                .opacity(0.6)
                .accessibilityHidden(true)
        }
    }
}

/// One symbol in a row's lead: larger beside a name than on the factory's
/// page.
struct LeadSymbol: View {
    enum Place: CGFloat {
        case row = 0.51
        case item = 0.45
    }

    let symbol: Symbol
    var paint = Paint.muted
    var place = Place.row

    @Environment(\.measures) private var measures

    var body: some View {
        symbol.image
            .font(.system(size: measures.leadSize * place.rawValue))
            .foregroundStyle(paint)
            .accessibilityHidden(true)
    }
}

/// A line of the factory page: a lead, what it is, and when.
struct Item<Lead: View>: View {
    let title: Text
    var second: SecondLine?
    var when: String?
    /// Lines the title is cut to, where the row opens the whole of it.
    var lines: Int? = 2
    @ViewBuilder var lead: Lead

    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        HStack(alignment: .top, spacing: Space.m) {
            lead.frame(width: measures.lead, height: measures.line)
            VStack(alignment: .leading, spacing: 0) {
                title
                    .font(Typeface.body)
                    .foregroundStyle(Paint.text)
                    .lineLimit(size.isAccessibilitySize ? nil : lines)
                if let second {
                    SecondLineView(line: second)
                }
                if size.isAccessibilitySize {
                    time
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            if !size.isAccessibilitySize {
                time.frame(minHeight: measures.line)
            }
        }
        .padding(.vertical, Space.s)
        .frame(minHeight: Space.tap, alignment: .top)
        .contentShape(.rect)
    }

    @ViewBuilder private var time: some View {
        if let when {
            Text(verbatim: when)
                .font(Typeface.subheadline)
                .foregroundStyle(Paint.muted)
                .fixedSize(horizontal: !size.isAccessibilitySize, vertical: false)
        }
    }
}

/// A list's heading: a board's column, a group of the factory's page.
struct Heading: View {
    let name: String
    /// How many are under it; with none, the heading alone, muted.
    var count: Int?

    var body: some View {
        Text("\(Text(verbatim: name)) \(number)")
            .font(Typeface.title3)
            .foregroundStyle(count == 0 ? Paint.muted : .text)
            .accessibilityAddTraits(.isHeader)
    }

    private var number: Text {
        Text(verbatim: count.map(String.init) ?? "")
            .fontWeight(.regular)
            .foregroundStyle(Paint.muted)
    }
}

/// Names a kind of row inside a list: "Channels".
struct SectionLabel: View {
    let name: LocalizedStringKey

    var body: some View {
        Text(name)
            .font(Typeface.footnote)
            .foregroundStyle(Paint.muted)
            .padding(.top, Space.xxl)
            .padding(.bottom, Space.xs)
            .accessibilityAddTraits(.isHeader)
    }
}

/// "Show all 37", "12 more".
struct ShowMore: View {
    let words: String

    var body: some View {
        Text(verbatim: words)
            .font(Typeface.subheadline)
            .foregroundStyle(Paint.muted)
            .frame(maxWidth: .infinity, minHeight: Space.tap, alignment: .leading)
            .contentShape(.rect)
    }
}
