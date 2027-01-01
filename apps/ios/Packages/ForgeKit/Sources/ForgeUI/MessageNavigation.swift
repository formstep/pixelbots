import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// One index per open conversation. Typing and scrolling reuse the last
/// set of names. Replacing or forgetting a board invalidates its targets.
@MainActor
final class MessageCatalog {
    struct Input: Equatable {
        let projects: [String]
        let cards: [CardInfo]
        let bots: [String]
        let files: [String: MessageDestination]
    }

    private var last: (Input, MessageNames)?

    func names(for input: Input) -> MessageNames {
        if let last, last.0 == input { return last.1 }
        let titles = Dictionary(input.cards.map { ($0.number, $0.title) }, uniquingKeysWith: { a, _ in a })
        let names = MessageNames(projects: input.projects, cards: titles, bots: input.bots, files: input.files)
        last = (input, names)
        return names
    }
}

extension EnvironmentValues {
    @Entry var messageNames: MessageNames?
    @Entry var messageLooks = Looks([])
}

extension FactoryStore {
    /// Only data already read through this connection. A phone never gets
    /// a file target; ambiguous file names stay plain text.
    func messageNames(includingFiles: Bool, catalog: MessageCatalog = MessageCatalog()) -> MessageNames {
        var files: [String: MessageDestination] = [:]
        var ambiguous: Set<String> = []
        if includingFiles, isHere {
            for project in projects.value ?? [] {
                let entries = ProjectFiles(project: project.name, files: shelf[files: project.name].value ?? [],
                                           documents: shelf.documents.value ?? []).entries
                for entry in entries {
                    let name: String
                    let destination: MessageDestination
                    switch entry {
                    case .file(let file):
                        name = file.name; destination = .file(project: project.name, name: file.name)
                    case .document(let document):
                        name = document.path; destination = .document(project: project.name, id: document.id)
                    }
                    if files[name] != nil { ambiguous.insert(name) }
                    files[name] = destination
                }
            }
        }
        for name in ambiguous { files[name] = nil }
        return catalog.names(for: .init(
            projects: (projects.value ?? []).map(\.name), cards: referenceCards,
            bots: (bots.value ?? []).map(\.id), files: files))
    }
}

extension Whereabouts {
    func follow(_ destination: MessageDestination) {
        switch destination {
        case .project(let name): push(.project(name))
        case .card(let number): push(.card(number))
        case .bot(let name): push(.bot(name))
        #if os(macOS)
        case .file(let project, let name): push(.file(project: project, name: name))
        case .document(let project, let id): push(.document(project: project, id: id))
        #else
        case .file, .document: break
        #endif
        }
    }
}
