import ForgeText
import ForgeWire
import SwiftUI

/// A project's own description is the only summary available from this Mac;
/// never invent a sentence about its progress from a count.
struct PhoneProjectRow: View {
    let project: ProjectInfo
    let seen: Seen

    @Environment(\.measures) private var measures

    private var standing: Standing? {
        if project.waits { return .asksYou }
        let cards = seen.store[board: project.name].value?.cards ?? []
        if cards.contains(where: { $0.standing == .known(.failed) }) {
            return cards.first { $0.standing == .known(.failed) }?.state
        }
        return cards.first { $0.standing == .known(.working) }?.state
    }

    var body: some View {
        let words = project.start
        Opening(
            place: .project(project.name),
            spoken: [inALine(project.name), words, standing?.word].compactMap(\.self).joined(separator: ", ")
        ) {
            HStack(spacing: Space.l) {
                VStack(alignment: .leading, spacing: Space.xs) {
                    Text(verbatim: inALine(project.name)).type(.headline).foregroundStyle(Paint.text)
                    if let words {
                        Text(verbatim: words).type(.subheadline).foregroundStyle(Paint.muted).lineLimit(2)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                if let standing, let mark = standing.mark {
                    Symbol(mark).drawn(beside: .subheadline, measures)
                        .foregroundStyle(Paint(markOf: standing))
                        .livingMarks(standing == .working)
                }
                Symbol.opens.drawn(beside: .subheadline, measures).foregroundStyle(Paint.muted)
            }
            .padding(.vertical, Space.m)
            .frame(minHeight: Space.tap)
            .contentShape(.rect)
        }
    }
}
