#if os(macOS)
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// A project's kept files and disk documents, each opened in its own reader.
struct DeskFiles: View {
    let session: Session
    let store: FactoryStore
    let project: String
    var back: (() -> Void)?
    var opening: String?

    @Environment(Whereabouts.self) private var whereabouts

    @Environment(\.deskDestination) private var destination

    /// Kept files and disk documents have independent, stable identities.
    @State private var chosen: ProjectFiles.ID?
    /// An older version of it, once you chose one.
    @State private var version: Int?

    var body: some View {
        let files = store.shelf[files: project]
        let documents = store.shelf.documents
        let entries = ProjectFiles(project: project, files: files.value ?? [], documents: documents.value ?? []).entries
        let initial = opening.flatMap { name in entries.first { entry in
            if case .file(let file) = entry { return file.name == name }
            return false
        } }
        let selected = entries.first { $0.id == chosen } ?? initial ?? (opening == nil ? entries.first : nil)
        let shown: FileInfo? = if case .file(let file) = selected { file } else { nil }
        let loaded = shown.flatMap { store.shelf[file: params($0)].value }
        DeskReading(
            isEmpty: files.value != nil && documents.value != nil && entries.isEmpty
                && files.problem == nil && documents.problem == nil && session.reach == nil && opening == nil,
            empty: EmptyGuidance(title: "No files yet", next: "Ask a pixelbot to save a file from this project.")
        ) {
            DeskLoaded(files, from: Desk.halo) { session.retry([.files(project: project)]) } content: { _ in EmptyView() }
            DeskLoaded(documents, from: Desk.halo) { session.retry([.documents]) } content: { _ in EmptyView() }
            ForEach(entries) { entry in
                let title = switch entry {
                case .file(let file): inALine(file.name)
                case .document(let document): Titled(document).words
                }
                let by = entry.by.map(inALine) ?? (entry.isKept ? "you" : nil)
                let under = [by, entry.atMs.map(session.moment.when)].compactMap(\.self).joined(separator: " · ")
                DeskReadingRow(
                    title: title, under: under.isEmpty ? nil : under, card: entry.sourceCard,
                    by: entry.by.flatMap { store.looks[$0] }, isChosen: entry.id == selected?.id
                ) {
                    (chosen, version) = (entry.id, nil)
                }
            }
        } shown: {
            if opening != nil, selected == nil, files.value != nil, files.problem == nil, session.reach == nil {
                EmptyLine("This file isn't here any more.")
            }
            if case .document(let document) = selected {
                DeskDocument(session: session, store: store, id: document.id, words: "").id(document.id)
            } else if let shown {
                DeskLoaded(store.shelf[file: params(shown)]) {
                    session.retry([need(shown)])
                } content: { file in
                    let (title, text) = Self.titled(file)
                    head(file, title)
                    DeskText(text: text, name: file.file.name).id(params(shown))
                }
            }
        }
        .underDeskHead("Files", back: DeskBackButton(name: inALine(project)) {
            if let back { back() } else { destination.does(.project(project)) }
        }) {
            HStack {
                Spacer()
                if store.isHere, let loaded {
                    DeskTalk(label: "Talk about \(inALine(project))", words: "\(project) ", file: FileContext(loaded))
                }
            }
        }
        .modifier(
            KeptUp(
                store: store,
                needs: Set([.bots, .files(project: project), .documents]).union(needs(selected))))
    }

    private func needs(_ entry: ProjectFiles.Entry?) -> Set<Need> {
        switch entry {
        case .file(let file): [need(file)]
        case .document(let document): [.document(document.id)]
        case nil: []
        }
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
                    Opening(place: .originalCard(card), spoken: "Card \(card)", taller: Space.xs) {
                        let name = store.title(ofCard: card).map { "\(inALine($0)) " } ?? ""
                        Text("From \(Text(verbatim: name))\(Text.cardNumber(card))")
                            .multilineTextAlignment(.leading)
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
                Section {
                    Button {
                        version = one.version == file.versions.first?.version ? nil : one.version
                    } label: {
                        Text(verbatim: "Version \(one.version), \(session.moment.when(one.atMs))")
                    }
                    if let card = one.card {
                        Button("Open card #\(card)", systemImage: "rectangle.on.rectangle") {
                            whereabouts.push(.originalCard(card))
                        }
                        .labelStyle(.titleAndIcon)
                    }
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

extension ProjectFiles.Entry {
    fileprivate var sourceCard: Int? {
        if case .file(let file) = self { file.newest.card } else { nil }
    }

    fileprivate var isKept: Bool {
        if case .file = self { true } else { false }
    }
}
#endif
