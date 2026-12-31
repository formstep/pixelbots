#if os(macOS)
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// The files a project's bots wrote, and yours: the last written first.
struct DeskFiles: View {
    let session: Session
    let store: FactoryStore
    let project: String

    /// The file's number, which stays its own when the name changes.
    @State private var chosen: Int?
    /// An older version of it, once you chose one.
    @State private var version: Int?

    var body: some View {
        let files = store.shelf[files: project]
        let shown = files.value?.first { $0.number == chosen } ?? files.value?.first
        DeskReading {
            if let problem = files.problem { EmptyLine("\(problem)") }
            if files.value?.isEmpty == true {
                EmptyLine("What the bots write for this project stands here.")
            }
            ForEach(files.value ?? [], id: \.number) { file in
                let by = file.newest.by
                DeskReadingRow(
                    title: inALine(file.name),
                    under: "\(by.map(inALine) ?? "you") · \(moment.when(file.newest.atMs))",
                    by: by.flatMap { store.looks[$0] }, isChosen: file.number == shown?.number
                ) {
                    (chosen, version) = (file.number, nil)
                }
            }
        } shown: {
            if let shown {
                let read = store.shelf[file: params(shown)]
                if let problem = read.problem { EmptyLine("\(problem)") }
                if let file = read.value {
                    head(file)
                    if file.shown.tainted { DeskOutside() }
                    DeskText(text: file.text, name: file.file.name).id(params(shown))
                }
            }
        }
        .modifier(
            KeptUp(
                store: store,
                needs: Set([.bots, .files(project: project)]).union(
                    shown.map { [.file(project: project, name: $0.name, version: version)] } ?? [])))
    }

    private var moment: Moment {
        Moment(session.clock.now(), calendar: session.clock.calendar)
    }

    private func params(_ file: FileInfo) -> FileParams {
        FileParams(factory: store.id, project: project, name: file.name, version: version)
    }

    /// Where it came from, and its older versions if it has any.
    private func head(_ file: FileDetail) -> some View {
        HStack(spacing: Space.m) {
            if let card = file.shown.card {
                Opening(place: .card(card), spoken: "Card \(card)", hasGround: true) {
                    Text(verbatim: "From \(store.title(ofCard: card).map(inALine) ?? "#\(card)")")
                        .type(.footnote)
                        .foregroundStyle(Paint.muted)
                        .lineLimit(1)
                }
                .hovered()
            }
            Spacer(minLength: 0)
            if file.versions.count > 1 {
                Menu {
                    ForEach(file.versions, id: \.version) { one in
                        Button {
                            version = one.version == file.versions.first?.version ? nil : one.version
                        } label: {
                            Text(verbatim: "Version \(one.version), \(moment.when(one.atMs))")
                        }
                    }
                } label: {
                    Text(verbatim: "Version \(file.shown.version) of \(file.versions.count)")
                        .type(.footnote)
                }
                .menuStyle(.button)
                .buttonStyle(.plain)
                .foregroundStyle(Paint.muted)
                .hovered()
                .fixedSize()
            }
        }
        .padding(.bottom, Space.m)
    }
}
#endif
