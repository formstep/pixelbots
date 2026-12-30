import SwiftUI

/// An app with an id of its own, so that the tests have a Keychain. It does
/// nothing.
@main struct KeysApp: App {
    var body: some Scene {
        WindowGroup { Text(verbatim: "Keys") }
    }
}
