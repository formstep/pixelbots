import AppKit
import CoreText
import Repository
import SwiftUI
import Testing

@testable import ForgeUI

// The icons are characters of two fonts of this package. A font that isn't
// found is drawn as another with no word about it, and a character it
// doesn't have as an empty box, so these ask Core Text which file each icon
// is drawn from and whether it has a shape there.

private func font(_ symbol: Symbol, _ size: CGFloat = 100) -> CTFont {
    Faces.register()
    return CTFontCreateWithName(symbol.face as CFString, size, nil)
}

private func glyph(_ symbol: Symbol, in font: CTFont) -> CGGlyph? {
    var characters = Array(String(symbol.glyph).utf16)
    var glyphs = [CGGlyph](repeating: 0, count: characters.count)
    guard CTFontGetGlyphsForCharacters(font, &characters, &glyphs, characters.count) else { return nil }
    return glyphs[0]
}

private func ink(_ symbol: Symbol) throws -> CGRect {
    let font = font(symbol)
    let glyph = try #require(glyph(symbol, in: font), "\(symbol)")
    // The font says each glyph's box is its whole square; its outline says
    // what's drawn.
    return try #require(CTFontCreatePathForGlyph(font, glyph, nil), "\(symbol)").boundingBoxOfPath
}

@Test func everyIconIsACharacterOfThePackagesOwnFonts() throws {
    #expect(Faces.isRegistered)
    let files = Faces.iconFiles.map { $0.resolvingSymlinksInPath().path }
    #expect(files.count == 2)
    for symbol in Symbol.allCases {
        let font = font(symbol)
        #expect(CTFontCopyPostScriptName(font) as String == symbol.face, "\(symbol)")
        let url = try #require(CTFontCopyAttribute(font, kCTFontURLAttribute) as? URL, "\(symbol)")
        #expect(files.contains(url.resolvingSymlinksInPath().path), "\(symbol) is \(url.path)")
        let ink = try ink(symbol)
        #expect(ink.width > 10 && ink.height > 10, "\(symbol) has no shape")
    }
}

/// One family in two cuts: a line, and the same shape filled where the name
/// says so.
@Test func aFilledIconIsOfTheFilledCut() {
    for symbol in Symbol.allCases {
        #expect(symbol.isFilled == symbol.rawValue.hasSuffix("-fill"), "\(symbol)")
        #expect(symbol.face == (symbol.isFilled ? Faces.filledIcons : Faces.icons), "\(symbol)")
    }
    let filled = Symbol.allCases.filter(\.isFilled)
    #expect(
        Set(filled) == [
                .chatChosen, .asksChosen, .resultsChosen, .activityChosen, .usedChosen, .pinned, .goes,
                .stopped, .macAway, .talk, .locked,
            ])
    for (plain, chosen) in [
            (Symbol.chat, Symbol.chatChosen), (.asks, .asksChosen), (.results, .resultsChosen),
            (.activity, .activityChosen), (.used, .usedChosen),
        ] {
        #expect(plain.glyph == chosen.glyph, "a chosen tab keeps its shape")
        #expect(chosen.rawValue == plain.rawValue + "-fill")
    }
}

/// A character's number says nothing of its shape, so the shapes are held
/// to what they must be: a mark's box is as wide as high, an exclamation
/// mark is thin, and what failed is a ring, not a cross.
/// What asks you is a tray, not the diamond it was, which said nothing of
/// waiting.
@Test func theMarksHaveTheirShapes() throws {
    for symbol in [Symbol.asks, .goes, .stopped, .failed, .noBot, .tooMany] {
        let ink = try ink(symbol)
        #expect(abs(ink.width - ink.height) < 4, "\(symbol): \(ink)")
    }
    #expect(try ink(.warns).width < 20)
    #expect(try ink(.opens).width < ink(.opens).height * 0.7)
    #expect(try ink(.menu).height < ink(.menu).width * 0.7)
    // A ring fills its box's sides; a cross of the same family doesn't.
    #expect(Symbol.asks.rawValue == "tray")
    #expect(Symbol.failed.rawValue == "warning-circle")
    #expect(try ink(.failed).width > 80)
    // Each is one shape: no two uses share a character but a tab's two cuts.
    let plain = Symbol.allCases.filter { !$0.rawValue.hasSuffix("-fill") || $0 == .goes || $0 == .stopped || $0 == .macAway }
    #expect(Set(plain.map(\.glyph)).count == plain.count)
}

/// The font puts the middle of every icon's square at one height, which is
/// what `Symbol.rise` counts on.
@Test func everyIconsSquareHasItsMiddleAtOneHeight() {
    for symbol in Symbol.allCases {
        let font = font(symbol)
        let middle = (CTFontGetAscent(font) - CTFontGetDescent(font)) / 2
        #expect(abs(middle - 43.75) < 0.01, "\(symbol): \(middle)")
        #expect(CTFontGetUnitsPerEm(font) == 1024)
    }
}

@Test func theIconsLicenseLiesBesideThemAndDesignMdNamesThem() throws {
    let file = try #require(Faces.iconFiles.first)
    let license = try String(
        contentsOf: file.deletingLastPathComponent().appending(path: "LICENSE"), encoding: .utf8)
    #expect(license.contains("MIT License"))
    #expect(license.contains("Phosphor Icons"))
    let design = try Repository.text("apps/ios/DESIGN.md")
    #expect(design.contains("**Phosphor** (version 2.1.2, MIT License)"))
}

/// What failed is calm where it's a row's lead and grey where a read failed,
/// and never told by its color alone: its row says "failed" in words.
@Test func whatFailedIsNotACross() {
    #expect(SystemSymbol.close.rawValue == "xmark", "a sheet still closes with the system's cross")
    #expect(!Symbol.allCases.contains { $0.rawValue == "x" || $0.rawValue == "xmark" })
    #expect(Symbol.failed.glyph != Symbol.warns.glyph)
}
