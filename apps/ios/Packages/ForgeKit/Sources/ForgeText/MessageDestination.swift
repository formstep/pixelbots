import Foundation

/// Only pages of the app; never a path to fetch or an external address.
public enum MessageDestination: Hashable, Sendable {
    case project(String)
    case card(Int)
    case bot(String)
    case file(project: String, name: String)
    case document(project: String, id: Int)

    public var url: URL {
        var parts = URLComponents()
        parts.scheme = "pixelbots-name"
        let values: [String]
        switch self {
        case .project(let name): parts.host = "project"; values = [name]
        case .card(let number): parts.host = "card"; values = [String(number)]
        case .bot(let name): parts.host = "bot"; values = [name]
        case .file(let project, let name): parts.host = "file"; values = [project, name]
        case .document(let project, let id): parts.host = "document"; values = [project, String(id)]
        }
        parts.queryItems = values.enumerated().map { URLQueryItem(name: String($0.offset), value: $0.element) }
        // Components above are constants and percent-encoded query values.
        guard let url = parts.url else { preconditionFailure("Invalid internal destination") }
        return url
    }

    public static func isInternal(_ url: URL) -> Bool { url.scheme == "pixelbots-name" }
}
