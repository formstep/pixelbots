import Foundation

/// Files of the repository this package is in.
public enum Repository {
    public static let root: URL = {
        // apps/ios/Packages/ForgeKit/Tests/Repository/Repository.swift
        (0..<7).reduce(URL(filePath: #filePath)) { url, _ in url.deletingLastPathComponent() }
    }()

    public static func text(_ path: String) throws -> String {
        try String(contentsOf: root.appending(path: path), encoding: .utf8)
    }

    public static func json<Value: Decodable>(_ type: Value.Type, _ path: String) throws -> Value {
        try JSONDecoder().decode(type, from: Data(contentsOf: root.appending(path: path)))
    }

    /// Every Swift file under `path`.
    public static func swift(under path: String) throws -> [(path: String, text: String)] {
        let folder = root.appending(path: path)
        let files = FileManager.default.enumerator(at: folder, includingPropertiesForKeys: nil)
        let swift = (files?.allObjects as? [URL] ?? []).filter { $0.pathExtension == "swift" }
        return try swift.map { ($0.lastPathComponent, try String(contentsOf: $0, encoding: .utf8)) }
    }
}
