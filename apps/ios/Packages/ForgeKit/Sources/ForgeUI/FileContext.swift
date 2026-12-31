import ForgeWire

/// A loaded project file: its name and version are shown before sending,
/// but only its stable number goes in the message.
struct FileContext: Hashable {
    let number: Int
    let name: String
    let version: Int

    init(number: Int, name: String, version: Int) {
        (self.number, self.name, self.version) = (number, name, version)
    }

    init(_ file: FileDetail) {
        self.init(number: file.file.number, name: file.file.name, version: file.shown.version)
    }

    var line: String { "from projects · file \(number)" }
}
