import CoreText
import SwiftUI

// The typefaces of apps/ios/DESIGN.md. The sans is a file in this package,
// under the SIL Open Font License, which lies beside it; the serif and the
// monospaced face are the system's. The icons are the two fonts of
// Microsoft's Fluent System Icons, under the MIT License, which lies beside
// them.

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

    /// The icons' two cuts, as their files call them: lines of one
    /// weight, and the same shapes filled.
    static let icons = "FluentSystemIcons-Regular"
    static let filledIcons = "FluentSystemIcons-Filled"
    static let iconsFolder = "Fluent"

    /// The files of the faces, in this package.
    static var files: [URL] {
        files(in: sans)
    }

    static var iconFiles: [URL] {
        files(in: iconsFolder)
    }

    private static func files(in folder: String) -> [URL] {
        Bundle.module.urls(forResourcesWithExtension: "ttf", subdirectory: "Fonts/\(folder)") ?? []
    }

    /// Makes the faces known to this process, once. A face that isn't known
    /// is drawn as the system's with no word about it.
    static func register() {
        _ = isRegistered
    }

    static let isRegistered: Bool = {
        let urls = files + iconFiles
        return !files.isEmpty && !iconFiles.isEmpty
            && urls.allSatisfy { CTFontManagerRegisterFontsForURL($0 as CFURL, .process, nil) }
    }()
}
