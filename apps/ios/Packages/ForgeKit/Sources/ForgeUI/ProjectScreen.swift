import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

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
