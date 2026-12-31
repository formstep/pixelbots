import SwiftUI
import Testing

@testable import ForgeUI

/// Forge's lines in a chat.
@MainActor
@Suite struct ForgeLines {
    @Test(arguments: [
        ("its work is in `main`; not tested.", ["its work is in ", "main", "; not tested."]),
        ("`a` and `b`", ["", "a", " and ", "b", ""]),
        ("plain", ["plain"]),
        // One that doesn't end is drawn as it is.
        ("it`s so", ["it`s so"]),
        ("`a` and `b", ["`a` and `b"]),
    ])
    func codeStandsBetweenTwoBackticks(_ words: String, _ parts: [String]) {
        #expect(ForgeLine.parts(of: words) == parts)
    }
}
