extension String {
    /// The longest id forged takes.
    private static let longestId = 63

    /// The id a folder's name gives, as crates/forge/src/folders.rs makes it:
    /// lowercase letters and digits from the first letter on, with `-` for
    /// anything else. None if it has no letter.
    public var asId: String? {
        let isLetter = { (c: Unicode.Scalar) in ("a"..."z").contains(c) }
        var id = ""
        for c in lowercased().unicodeScalars.drop(while: { !isLetter($0) }) {
            if isLetter(c) || ("0"..."9").contains(c) {
                id.unicodeScalars.append(c)
            } else if id.last != "-" {
                id.append("-")
            }
        }
        id = String(id.prefix(Self.longestId))
        while id.last == "-" { id.removeLast() }
        return id.isEmpty ? nil : id
    }
}
