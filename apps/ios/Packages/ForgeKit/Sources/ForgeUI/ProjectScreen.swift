import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// A project's cards under their columns, and how its instructions begin
/// (docs/spec-ios.md §5.7). Its chat is the screen this one is pushed from.
struct ProjectScreen: View {
    let session: Session
    let store: FactoryStore
    let name: String
    let tab: Tabs

    /// The columns shown whole, once "Show all 37" was tapped.
    @State private var whole: Set<String> = []
    @State private var showsAbout = false

    var body: some View {
        let board = store[board: name]
        let project = store.project(name)
        let isGone = store.projects.value != nil && project == nil
        Page(
            session, store, tab,
            needs: isGone ? [.projects] : [.bots, .projects, .asks, .board(project: name)],
            problems: isGone
                ? [store.projects.problem]
                : [board.problem, store.projects.problem, store.bots.problem, store.asks.problem],
            isRead: isGone || board.value != nil && store.bots.isSettled, hasPrompt: false
        ) { _ in
        } content: { seen in
            if isGone {
                EmptyLine("\(inALine(name)) isn't there any more.")
            } else if let board = board.value {
                cards(BoardList(board), seen)
                if let project {
                    AboutRow(words: project.words) { showsAbout = true }
                }
            }
        }
        .environment(\.phoneTalk, isGone ? nil : .project(name))
        .sheet(isPresented: $showsAbout) {
            if let project {
                AboutSheet(session: session, project: project, leader: store.leader)
            }
        }
    }

    @ViewBuilder
    private func cards(_ list: BoardList, _ seen: Seen) -> some View {
        if list.columns.isEmpty {
            EmptyLine("No cards yet. Write to \(inALine(name)) for a first one.")
        } else {
            ForEach(list.columns) { column in
                self.column(column, seen, isFirst: column.id == list.columns.first?.id)
            }
        }
    }

    @ViewBuilder
    private func column(_ column: BoardList.Column, _ seen: Seen, isFirst: Bool) -> some View {
        let count = column.cards.count
        // The first stands as near under the bar as on every other page.
        SectionLabel(name: "\(column.name) \(count)", isFirst: isFirst)
        let cards = whole.contains(column.id) ? column.cards : column.folded
        ForEach(cards, id: \.number) { card in
            row(card, seen)
        }
        if cards.count < count {
            Button {
                whole.insert(column.id)
            } label: {
                ShowMore(words: "Show all \(count)")
            }
            .buttonStyle(.plain)
            .hovered()
        }
    }

    private func row(_ card: CardInfo, _ seen: Seen) -> some View {
        let second = seen.second(of: card)
        let title = inALine(card.title)
        return Opening(place: .card(card.number), spoken: "\(title), \(second.spoken)") {
            Row {
                LeadView(lead: seen.lead(of: card), beside: second)
            } main: {
                RowText(title: Text(verbatim: held(title)), second: second)
            } tail: {
            }
        }
    }
}

/// How a project's instructions begin, at the end of its page. A tap opens
/// them whole.
private struct AboutRow: View {
    let words: String
    let open: () -> Void

    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        if !words.isEmpty {
            Button(action: open) {
                Row(hasLead: false) {
                } main: {
                    RowText(title: Text("About"))
                    if !size.isAccessibilitySize {
                        SecondLineView(line: SecondLine(.words(words)))
                            .lineLimit(2)
                    }
                } tail: {
                }
            }
            .buttonStyle(.plain)
            .hovered()
            .accessibilityLabel(Text(verbatim: spoken))
            .padding(.top, Space.xxxl)
        }
    }

    private var spoken: String {
        let ends = words.last.map { ".!?…".contains($0) } ?? true
        return "About. \(words)\(ends ? "" : ".") Opens its instructions."
    }
}

/// What its page opens from how its instructions begin.
struct AboutSheet: View {
    let session: Session
    let project: ProjectInfo
    let leader: Leader

    var body: some View {
        Sheet(session: session, title: Text(verbatim: inALine(project.name))) {
            About(project: project, leader: leader)
        }
    }
}

/// A project's instructions whole, its bots and its folder.
struct About: View {
    let project: ProjectInfo
    let leader: Leader

    var body: some View {
        VStack(alignment: .leading, spacing: Space.l) {
            MarkdownView(text: project.about).equatable()
            Facts(facts: facts)
            note
                .type(.footnote)
                .foregroundStyle(Paint.muted)
        }
        .padding(.top, Space.xs)
    }

    var facts: [Fact] {
        let team = project.team(leader).joined(separator: ", ")
        return [
            team.isEmpty ? nil : Fact("bots", team),
            project.folder.map {
                Fact("in", "the folder \(inALine($0)) on your Mac")
            },
        ].compactMap(\.self)
    }

    private var note: Text {
        if let lead = leader.called {
            Text(
                "These are the project's instructions: every bot follows them here. Write to \(lead) to change them."
            )
        } else {
            Text("These are the project's instructions: every bot follows them here.")
        }
    }
}

/// The Mac's names beside their values, or at the accessibility sizes over
/// them.
struct Facts: View {
    let facts: [Fact]
    /// Whether their names are long.
    var isWide = false

    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        let isLarge = size.isAccessibilitySize
        let names = measures.subheadline.size * (isWide ? Fixed.wideFactName : Fixed.factName)
        let side = isLarge
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 0))
            : AnyLayout(HStackLayout(alignment: .firstTextBaseline, spacing: Space.m))
        VStack(alignment: .leading, spacing: isLarge ? Space.s : Space.xs) {
            ForEach(Array(facts.enumerated()), id: \.offset) { _, fact in
                side {
                    Text(verbatim: fact.name)
                        .foregroundStyle(Paint.muted)
                        .frame(width: isLarge ? nil : names, alignment: .leading)
                    value(of: fact)
                        .foregroundStyle(Paint.text)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
                .type(.subheadline)
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(Text(verbatim: "\(fact.name), \(spoken(fact))"))
            }
        }
    }

    @ViewBuilder
    private func value(of fact: Fact) -> some View {
        switch fact.whose {
        case .forges: Text.coded(fact.value, measures, in: .subheadline)
        case .theirs: Text(verbatim: held(fact.value))
        case .printed:
            Text(verbatim: unbroken(fact.value))
                .font(measures.mono(.footnote))
                .type(.footnote)
        }
    }

    private func spoken(_ fact: Fact) -> String {
        fact.whose == .forges ? fact.value.spoken : fact.value
    }
}
