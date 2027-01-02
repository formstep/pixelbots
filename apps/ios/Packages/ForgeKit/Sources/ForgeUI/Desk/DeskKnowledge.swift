#if os(macOS)
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// What everybody in the factory goes by: its glossary, its documents and
/// what was decided. Bots write most of it; it's here to be read.
struct DeskKnowledge: View {
    let session: Session
    let store: FactoryStore

    @State private var chosen: Int?
    @State private var words = ""

    var body: some View {
        let documents = store.shelf.documents
        let retry = { session.retry([.bots, .documents]) }
        let knowledge = Knowledge(factory: documents.value ?? [])
        let shown = knowledge.groups.flatMap(\.documents).first { $0.id == chosen }?.id ?? knowledge.first?.id
        let groups = knowledge.groups(with: words)
        DeskReading(
            isEmpty: documents.value != nil && knowledge.groups.isEmpty && documents.problem == nil && session.reach == nil,
            empty: EmptyGuidance(title: "No shared documents yet", next: "Ask the lead in Chat to record a decision or define a term.")
        ) {
            DeskSearch(prompt: "Find", words: $words)
            DeskLoaded(documents, from: Desk.halo, retry: retry) { _ in
                if groups.isEmpty, !words.isEmpty, documents.problem == nil {
                    EmptyLine("No matching documents. Try another title or clear the search.").padding(Desk.halo)
                }
                ForEach(groups, id: \.name) { group in
                    DeskGroupName(words: group.name)
                    ForEach(group.documents, id: \.id) { document in
                        DeskReadingRow(
                            title: Titled(document).words, symbol: document.kind.symbol,
                            isChosen: document.id == shown
                        ) {
                            chosen = document.id
                        }
                    }
                }
            }
        } shown: {
            if let shown {
                DeskDocument(session: session, store: store, id: shown, words: words).id(shown)
            }
        }
        .underDeskHead("Knowledge") {}
        .modifier(
            KeptUp(
                store: store,
                needs: Set([.bots, .documents]).union(shown.map { [.document($0)] } ?? [])))
    }
}

extension Word<DocumentInfo.Kind> {
    fileprivate var symbol: Symbol {
        switch self {
        case .known(.glossary): .book
        case .known(.decision): .decision
        case .known(.brief): .brief
        case .known(.product): .product
        case .known(.design): .design
        case .other: .document
        }
    }

    /// What it is, under its name.
    fileprivate var name: String {
        switch self {
        case .known(.glossary): "What the words mean"
        case .known(.decision): "Decision"
        case .known(.brief): "Spec"
        case .known(.product): "What it's for"
        case .known(.design): "How it looks"
        case .other: "Document"
        }
    }
}

struct DeskDocument: View {
    let session: Session
    let store: FactoryStore
    let id: Int
    /// Looked for in a glossary's terms too.
    let words: String

    /// Why its pin didn't change.
    @State private var problem: String?

    var body: some View {
        DeskLoaded(store.shelf[document: id]) { session.retry([.document(id)]) } content: { document in
            let info = document.artifact
            let glossary = info.kind == .known(.glossary) ? Glossary(document.text) : nil
            head(info)
            if let glossary, !glossary.terms.isEmpty {
                DeskGlossary(glossary: glossary, words: words)
            } else {
                DeskText(text: document.text.withoutTitle(info.title), name: info.path)
            }
        }
    }

    private func pin(_ document: DocumentInfo) {
        Task { problem = await store.pin(document, !document.pinned) }
    }

    /// Its name; under it what it is, and who changed it last and when.
    private func head(_ document: DocumentInfo) -> some View {
        let titled = Titled(document)
        let kind = [document.kind.name, titled.number].compactMap(\.self).joined(separator: " ")
        let by = [document.by.map(inALine), document.atMs.map(session.moment.when)]
            .compactMap(\.self).joined(separator: " · ")
        let pins: LocalizedStringKey = document.pinned ? "Take its pin off" : "Pin it to the top"
        return DeskPageHead(title: titled.words) {
            HStack(spacing: Space.xs) {
                Text(verbatim: by.isEmpty ? kind : "\(kind) ·")
                if let bot = document.by { FaceView(look: store.looks[bot], pixel: Pixel.name) }
                Text(verbatim: by)
                Button { pin(document) } label: {
                    (document.pinned ? Symbol.pinned : .pin).drawn(Desk.icon)
                        .frame(width: Desk.tile, height: Desk.tile)
                        .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .hovered(Desk.tileCorner, wider: 0, taller: 0)
                .padding(.leading, Space.xs)
                .help(pins)
                .accessibilityLabel(pins)
            }
            .type(.subheadline)
            .foregroundStyle(Paint.muted)
            .help(Text(verbatim: inALine(document.path)))
            if let problem { FailureLine(words: flowing(problem)) }
        }
    }
}

/// The words and what they mean, under their letters.
private struct DeskGlossary: View {
    let glossary: Glossary
    let words: String

    var body: some View {
        let found = glossary.terms(with: words)
        // The list beside it is searched with the same words, so one that no
        // term has leaves them all.
        let terms = found.isEmpty ? glossary.terms(with: "") : found
        ForEach(Array(terms.enumerated()), id: \.offset) { at, term in
            let isFirst = at == 0 || terms[at - 1].letter != term.letter
            HStack(alignment: .firstTextBaseline, spacing: Space.l) {
                Text(verbatim: isFirst ? term.letter : "")
                    .type(.headline)
                    .foregroundStyle(Paint.muted)
                    .frame(width: Desk.letter, alignment: .leading)
                    .accessibilityHidden(true)
                VStack(alignment: .leading, spacing: Space.xs) {
                    Text(verbatim: inALine(term.name)).type(.headline).foregroundStyle(Paint.text)
                    MarkdownView(text: term.meaning, style: .deskMuted).equatable()
                }
                .textSelection(.enabled)
            }
            .padding(.top, at == 0 ? 0 : isFirst ? Space.xl : Space.m)
            // What can be selected would go unheard in a combined one.
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(Text(verbatim: "\(inALine(term.name)): \(inALine(term.meaning))"))
        }
    }
}

extension Glossary.Term {
    fileprivate var letter: String { inALine(name).prefix(1).uppercased() }
}

/// A field to look for something.
struct DeskSearch: View {
    let prompt: LocalizedStringKey
    @Binding var words: String

    var body: some View {
        HStack(spacing: Space.s) {
            Symbol.search.drawn(Desk.icon).foregroundStyle(Paint.muted)
            TextField(prompt, text: $words).textFieldStyle(.plain)
            if !words.isEmpty {
                DeskButton(symbol: .close, spoken: "Clear") { words = "" }
                    .padding(.vertical, -Space.s)
            }
        }
        .type(.body)
        .padding(.horizontal, Space.l)
        .padding(.vertical, Space.s)
        .modifier(PromptGround(corner: Space.tap / 2))
    }
}
#endif
