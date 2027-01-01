import ForgeText
import ForgeWire
import SwiftUI

/// The same project symbol as the busy list, muted rather than a chat plate.
/// Quiet projects keep their description, last-used time and unread mark.
struct PhoneQuietProjectRow: View {
    let project: ProjectInfo
    let seen: Seen

    var body: some View {
        let name = inALine(project.name)
        let time = seen.moment.brief(project.lastAtMs)
        let isNew = seen.store.hasNews(in: project.name)
        Opening(
            place: .project(project.name),
            spoken: [name, project.start, time, isNew ? "new messages" : nil]
                .compactMap(\.self).joined(separator: ", ")
        ) {
            HStack(spacing: Space.l) {
                Symbol.projects.drawn(Space.xl).foregroundStyle(Paint.muted)
                    .frame(width: Space.xl)
                    .accessibilityHidden(true)
                VStack(alignment: .leading, spacing: Space.xs) {
                    HStack(alignment: .firstTextBaseline, spacing: Space.s) {
                        Text(verbatim: name).type(.headline).foregroundStyle(Paint.text)
                            .lineLimit(1)
                            .frame(maxWidth: .infinity, alignment: .leading)
                        Text(verbatim: time).type(.footnote).foregroundStyle(Paint.muted)
                            .fixedSize()
                    }
                    HStack(spacing: Space.s) {
                        if let start = project.start {
                            Text(verbatim: held(start)).type(.subheadline).foregroundStyle(Paint.muted)
                                .lineLimit(1)
                        }
                        Spacer(minLength: 0)
                        if isNew { Unread() }
                    }
                }
            }
            .frame(minHeight: Phone.projectRow)
            .padding(.vertical, Space.s)
            .contentShape(.rect)
        }
    }
}
