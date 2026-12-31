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
        let knowledge = Knowledge(documents.value ?? [])
        let shown = chosen ?? knowledge.first?.id
        let groups = knowledge.groups(with: words)
        DeskReading {
            DeskSearch(prompt: "Find", words: $words).padding(.bottom, Space.s)
            if let problem = documents.problem { EmptyLine("\(problem)") }
            if documents.value?.isEmpty == true {
                EmptyLine("Nothing is written down yet.")
            } else if groups.isEmpty, documents.value != nil {
                EmptyLine("No document is called that.")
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
    fileprivate var symbol: String {
        switch self {
        case .known(.glossary): "character.book.closed"
        case .known(.decision): "checkmark.seal"
        case .known(.brief): "list.bullet.rectangle"
        case .known(.product): "shippingbox"
        case .known(.design): "paintbrush"
        case .other: "doc.text"
        }
    }

    /// What it is, over its name.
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

private struct DeskDocument: View {
    let session: Session
    let store: FactoryStore
    let id: Int
    /// Looked for in a glossary's terms too.
    let words: String

    /// Why its pin didn't change.
    @State private var problem: String?

    var body: some View {
        let read = store.shelf[document: id]
        if let problem = read.problem { EmptyLine("\(problem)") }
        if let document = read.value {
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

    /// What it is, its name, and who changed it last.
    private func head(_ document: DocumentInfo) -> some View {
        let moment = Moment(session.clock.now(), calendar: session.clock.calendar)
        let titled = Titled(document)
        return VStack(alignment: .leading, spacing: Space.s) {
            Text(verbatim: [document.kind.name, titled.number].compactMap(\.self).joined(separator: " "))
                .type(.footnote)
                .foregroundStyle(Paint.muted)
            Text(verbatim: titled.words)
                .type(.largeTitle)
                .foregroundStyle(Paint.text)
                .accessibilityAddTraits(.isHeader)
            HStack(spacing: Space.s) {
                if let by = document.by {
                    FaceView(look: store.looks[by], pixel: Pixel.name)
                    Text(verbatim: inALine(by))
                }
                if let at = document.atMs { Text(verbatim: moment.when(at)) }
                Button { pin(document) } label: {
                    Image(systemName: document.pinned ? "pin.fill" : "pin")
                        .frame(width: Desk.tile, height: Desk.tile)
                        .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .hovered()
                .help(document.pinned ? "Take its pin off" : "Pin it to the top")
                .accessibilityLabel(document.pinned ? "Take its pin off" : "Pin it to the top")
                if let problem { Text(verbatim: problem).foregroundStyle(Paint.bad) }
            }
            .type(.footnote)
            .foregroundStyle(Paint.muted)
            .help(Text(verbatim: inALine(document.path)))
        }
        .textSelection(.enabled)
        .padding(.bottom, Space.xxl)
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

/// A field to look for something, on the prompt's glass.
struct DeskSearch: View {
    let prompt: LocalizedStringKey
    @Binding var words: String

    var body: some View {
        HStack(spacing: Space.s) {
            Image(systemName: "magnifyingglass").foregroundStyle(Paint.muted)
            TextField(prompt, text: $words).textFieldStyle(.plain)
            if !words.isEmpty {
                DeskButton(symbol: "xmark", spoken: "Clear") { words = "" }
                    .padding(.vertical, -Space.s)
            }
        }
        .type(.body)
        .padding(.horizontal, Space.l)
        .padding(.vertical, Space.s)
        .glassEffect(.regular.interactive(), in: .capsule)
    }
}
#endif
