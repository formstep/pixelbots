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
    var back: (() -> Void)?

    @Environment(\.deskDestination) private var destination

    /// The file's number, which stays its own when the name changes.
    @State private var chosen: Int?
    /// An older version of it, once you chose one.
    @State private var version: Int?

    var body: some View {
        let files = store.shelf[files: project]
        let shown = files.value?.first { $0.number == chosen } ?? files.value?.first
        let loaded = shown.flatMap { store.shelf[file: params($0)].value }
        DeskReading(
            isEmpty: files.value?.isEmpty == true,
            empty: "What the bots write for this project stands here."
        ) {
            DeskLoaded(files, from: Desk.halo) { session.retry([.files(project: project)]) } content: { files in
                ForEach(files, id: \.number) { file in
                    let by = file.newest.by
                    DeskReadingRow(
                        title: inALine(file.name),
                        under: "\(by.map(inALine) ?? "you") · \(session.moment.when(file.newest.atMs))",
                        by: by.flatMap { store.looks[$0] }, isChosen: file.number == shown?.number
                    ) {
                        (chosen, version) = (file.number, nil)
                    }
                }
            }
        } shown: {
            if let shown {
                DeskLoaded(store.shelf[file: params(shown)]) {
                    session.retry([need(shown)])
                } content: { file in
                    let (title, text) = Self.titled(file)
                    head(file, title)
                    if file.shown.tainted { DeskOutside() }
                    DeskText(text: text, name: file.file.name).id(params(shown))
                }
            }
        }
        .underDeskHead("") {
            HStack {
                Button { if let back { back() } else { destination.does(.project(project)) } } label: {
                    Label { Text(verbatim: inALine(project)) } icon: { Symbol.back.drawn(Desk.icon) }
                }
                .buttonStyle(AnswerStyle(isQuiet: true))
                Spacer()
                if store.isHere, let loaded {
                    DeskTalk(label: "Talk about \(inALine(project))", words: "\(project) ", file: FileContext(loaded))
                }
            }
        }
        .modifier(
            KeptUp(
                store: store,
                needs: Set([.bots, .files(project: project)]).union(shown.map { [need($0)] } ?? [])))
    }

    private func need(_ file: FileInfo) -> Need {
        .file(project: project, name: file.name, version: version)
    }

    /// A text's own heading is its name on the page; the list has the file's.
    private static func titled(_ file: FileDetail) -> (title: String, rest: String) {
        let name = inALine(file.file.name)
        guard name.hasSuffix(".md"), let own = file.text.headed, !own.title.contains(where: "`*_[".contains)
        else { return (name, file.text) }
        return own
    }

    private func params(_ file: FileInfo) -> FileParams {
        FileParams(factory: store.id, project: project, name: file.name, version: version)
    }

    /// Its name; under it where it came from, and its older versions if it
    /// has any.
    private func head(_ file: FileDetail, _ title: String) -> some View {
        DeskPageHead(title: title) {
            HStack(spacing: Space.xl) {
                if let card = file.shown.card {
                    Opening(place: .card(card), spoken: "Card \(card)", taller: Space.xs) {
                        Text(verbatim: "From \(store.title(ofCard: card).map(inALine) ?? "#\(card)")")
                            .lineLimit(1)
                    }
                }
                if file.versions.count > 1 { versions(file) }
            }
            .type(.subheadline)
            .foregroundStyle(Paint.muted)
        }
    }

    private func versions(_ file: FileDetail) -> some View {
        Menu {
            ForEach(file.versions, id: \.version) { one in
                Button {
                    version = one.version == file.versions.first?.version ? nil : one.version
                } label: {
                    Text(verbatim: "Version \(one.version), \(session.moment.when(one.atMs))")
                }
            }
        } label: {
            DeskChoiceLabel(words: "Version \(file.shown.version) of \(file.versions.count)")
        }
        .menuStyle(.button)
        .buttonStyle(.plain)
        .hovered()
        .fixedSize()
    }
}
#endif
