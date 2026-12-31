// A new factory, as crates/forge-proto has it. Only the Mac app asks for one.

/// A folder on the Mac, and what a factory calls it.
public struct NewFolder: Codable, Hashable, Sendable {
    public var name: String
    public var path: String

    public init(name: String, path: String) { (self.name, self.path) = (name, path) }
}

/// For `factory.init`.
public struct NewFactoryParams: Codable, Hashable, Sendable {
    /// An empty or new folder.
    public var path: String
    public var id: String
    public var name: String
    /// Your code, which its first project works in.
    public var folder: NewFolder?

    public init(path: String, id: String, name: String, folder: NewFolder?) {
        (self.path, self.id, self.name, self.folder) = (path, id, name, folder)
    }
}
