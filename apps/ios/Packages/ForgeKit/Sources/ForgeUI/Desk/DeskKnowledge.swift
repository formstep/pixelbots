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

    var body: some View {
        let documents = store.shelf.documents
        let knowledge = Knowledge(documents.value ?? [])
        let shown = chosen ?? knowledge.first?.id
        DeskReading {
            if let problem = documents.problem { EmptyLine("\(problem)") }
            if documents.value?.isEmpty == true {
                EmptyLine("Nothing is written down yet.")
            }
            ForEach(knowledge.groups, id: \.name) { group in
                DeskGroupName(words: group.name)
                ForEach(group.documents, id: \.id) { document in
                    DeskReadingRow(title: inALine(document.title), isChosen: document.id == shown) {
                        chosen = document.id
                    }
                }
            }
        } shown: {
            if let shown {
                DeskDocument(session: session, store: store, id: shown).id(shown)
            }
        }
        .underDeskHead("Knowledge") {}
        .modifier(
            KeptUp(
                store: store,
                needs: Set([.bots, .documents]).union(shown.map { [.document($0)] } ?? [])))
    }
}

private struct DeskDocument: View {
    let session: Session
    let store: FactoryStore
    let id: Int

    var body: some View {
        let read = store.shelf[document: id]
        if let problem = read.problem { EmptyLine("\(problem)") }
        if let document = read.value {
            if document.artifact.kind == .known(.glossary) {
                let glossary = Glossary(document.text)
                if glossary.terms.isEmpty {
                    DeskText(text: document.text, name: document.artifact.path)
                } else {
                    DeskGlossary(glossary: glossary)
                }
            } else {
                DeskText(text: document.text, name: document.artifact.path)
            }
            foot(document.artifact)
        }
    }

    /// `lead changed it on 12 December · knowledge/GLOSSARY.md`
    private func foot(_ document: DocumentInfo) -> some View {
        let clock = session.clock
        let moment = Moment(clock.now(), calendar: clock.calendar)
        let changed = document.atMs.map { at in
            "Last changed by \(document.by.map(inALine) ?? "somebody"), \(moment.when(at))"
        }
        return Text(verbatim: [changed, inALine(document.path)].compactMap(\.self).joined(separator: " · "))
            .type(.footnote)
            .foregroundStyle(Paint.muted)
            .textSelection(.enabled)
            .padding(.top, Space.xl)
    }
}

/// The words and what they mean, to look one up.
private struct DeskGlossary: View {
    let glossary: Glossary

    @State private var words = ""

    var body: some View {
        let terms = glossary.terms(with: words)
        DeskSearch(prompt: "Find a word", words: $words)
            .padding(.bottom, Space.l)
        if terms.isEmpty { EmptyLine("No word like that yet.") }
        ForEach(Array(terms.enumerated()), id: \.offset) { _, term in
            HStack(alignment: .firstTextBaseline, spacing: Space.l) {
                Text(verbatim: inALine(term.name))
                    .type(.headline)
                    .foregroundStyle(Paint.text)
                    .frame(width: Desk.term, alignment: .leading)
                MarkdownView(text: term.meaning, style: .desk).equatable()
            }
            .textSelection(.enabled)
            .padding(.vertical, Space.m)
            .accessibilityElement(children: .combine)
        }
    }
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
