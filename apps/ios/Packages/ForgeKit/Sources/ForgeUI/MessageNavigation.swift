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
        var files: [String: [FileInfo]] = [:]
        var documents: [DocumentInfo] = []

        /// Build the lookup only when the source lists change. Display
        /// order and pinning have no bearing on a name's uniqueness.
        var destinations: [String: MessageDestination] {
            var found: [String: MessageDestination] = [:]
            var ambiguous: Set<String> = []
            func add(_ name: String, _ target: MessageDestination) {
                if found.updateValue(target, forKey: name) != nil { ambiguous.insert(name) }
            }
            let byProject = Dictionary(grouping: documents, by: \.project)
            for project in projects {
                for file in files[project] ?? [] where file.project == project {
                    add(file.name, .file(project: project, name: file.name))
                }
                for document in byProject[project] ?? [] {
                    add(document.path, .document(project: project, id: document.id))
                }
            }
            for name in ambiguous { found[name] = nil }
            return found
        }
    }

    private var last: (Input, MessageNames)?

    func names(for input: Input) -> MessageNames {
        if let last, last.0 == input { return last.1 }
        let titles = Dictionary(input.cards.map { ($0.number, $0.title) }, uniquingKeysWith: { a, _ in a })
        let names = MessageNames(projects: input.projects, cards: titles, bots: input.bots, files: input.destinations)
        last = (input, names)
        return names
    }
}

extension EnvironmentValues {
    @Entry var messageNames: MessageNames?
}

extension FactoryStore {
    /// Only data already read through this connection. A phone never gets
    /// a file target; ambiguous file names stay plain text.
    func messageNames(includingFiles: Bool, catalog: MessageCatalog = MessageCatalog()) -> MessageNames {
        var input = MessageCatalog.Input(
            projects: (projects.value ?? []).map(\.name), cards: referenceCards,
            bots: (bots.value ?? []).map(\.id))
        if includingFiles, isHere {
            input.documents = shelf.documents.value ?? []
            for project in input.projects {
                input.files[project] = shelf[files: project].value ?? []
            }
        }
        return catalog.names(for: input)
    }
}

extension Whereabouts {
    func follow(_ destination: MessageDestination) {
        switch destination {
        case .project(let name): push(.project(name))
        case .card(let number): push(.originalCard(number))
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
