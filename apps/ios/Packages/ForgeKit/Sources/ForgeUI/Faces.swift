import CoreText
import SwiftUI

// The typefaces of apps/ios/DESIGN.md. The sans is a file in this package,
// under the SIL Open Font License, which lies beside it; the serif and the
// monospaced face are the system's.

/// The face of everything Forge or a person says.
enum Faces {
    /// Its family, and the folder its file and license are in.
    static let sans = "Figtree"

    /// The name of the face of a weight, as the file calls it. With Bold
    /// Text each is the next heavier one.
    static func name(_ weight: Font.Weight, isBold: Bool) -> String {
        let cut =
            switch weight {
            case .bold: isBold ? "ExtraBold" : "Bold"
            case .semibold: isBold ? "Bold" : "SemiBold"
            default: isBold ? "SemiBold" : "Regular"
            }
        return "\(sans)-\(cut)"
    }

    /// The files of the faces, in this package.
    static var files: [URL] {
        Bundle.module.urls(forResourcesWithExtension: "ttf", subdirectory: "Fonts/\(sans)") ?? []
    }

    /// Makes the faces known to this process, once. A face that isn't known
    /// is drawn as the system's with no word about it.
    static func register() {
        _ = isRegistered
    }

    static let isRegistered: Bool = {
        let urls = files
        return !urls.isEmpty
            && urls.allSatisfy { CTFontManagerRegisterFontsForURL($0 as CFURL, .process, nil) }
    }()
}
