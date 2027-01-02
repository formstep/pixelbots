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
            PhoneProjectLine(symbol: .projects, paint: .muted, name: name, detail: project.start, isNew: isNew) {
                Text(verbatim: time).type(.subheadline).foregroundStyle(Paint.muted)
            }
            .padding(.vertical, Space.s)
            .contentShape(.rect)
        }
    }
}
