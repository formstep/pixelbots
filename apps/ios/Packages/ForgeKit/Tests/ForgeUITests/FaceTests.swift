import AppKit
import CoreText
import Repository
import SwiftUI
import Testing

@testable import ForgeText
@testable import ForgeUI

// The typeface is a file of this package. A face that isn't found is drawn
// as the system's with no word about it, so these ask Core Text which file
// each name leads to.

private let weights: [Font.Weight] = [.regular, .semibold, .bold]

private func face(_ weight: Font.Weight, isBold: Bool = false) -> CTFont {
    Faces.register()
    return CTFontCreateWithName(Faces.name(weight, isBold: isBold) as CFString, 17, nil)
}

private func width(_ text: String, _ font: CTFont) -> CGFloat {
    let line = CTLineCreateWithAttributedString(
        NSAttributedString(string: text, attributes: [.font: font]))
    return CTLineGetTypographicBounds(line, nil, nil, nil)
}

@Test func everyWeightIsAFaceOfThePackagesOwnFile() throws {
    #expect(Faces.isRegistered)
    let files = Faces.files.map { $0.resolvingSymlinksInPath().path }
    #expect(files.count == 1)
    for isBold in [false, true] {
        for weight in weights {
            let name = Faces.name(weight, isBold: isBold)
            let font = face(weight, isBold: isBold)
            #expect(CTFontCopyPostScriptName(font) as String == name)
            #expect(CTFontCopyFamilyName(font) as String == Faces.sans)
            let url = try #require(CTFontCopyAttribute(font, kCTFontURLAttribute) as? URL, "\(name)")
            #expect(files.contains(url.resolvingSymlinksInPath().path), "\(name) is \(url.path)")
        }
    }
}

@Test func boldTextMakesEveryWeightHeavier() {
    let heaviness = { (font: CTFont) -> CGFloat in
        let traits = CTFontCopyTraits(font) as? [CFString: Any]
        return traits?[kCTFontWeightTrait] as? CGFloat ?? 0
    }
    for weight in weights {
        #expect(heaviness(face(weight, isBold: true)) > heaviness(face(weight)), "\(weight)")
    }
    #expect(heaviness(face(.bold)) > heaviness(face(.semibold)))
    #expect(heaviness(face(.semibold)) > heaviness(face(.regular)))
    #expect(Measures(.large, isBold: true).isBold && !Measures(.large).isBold)
}

@Test func theFacesLicenseLiesBesideItAndDesignMdNamesIt() throws {
    let file = try #require(Faces.files.first)
    let license = try String(
        contentsOf: file.deletingLastPathComponent().appending(path: "OFL.txt"), encoding: .utf8)
    #expect(license.contains("SIL Open Font License, Version 1.1"))
    #expect(license.contains("The \(Faces.sans) Project Authors"))
    // It has no Reserved Font Name, which a file kept as it came wouldn't break anyway.
    #expect(!license.contains("with Reserved Font Name"))
    let design = try Repository.text("apps/ios/DESIGN.md")
    #expect(design.contains("**\(Faces.sans)**"))
}

@Test func theFaceHasWhatTheScreensWrite() {
    for weight in weights {
        let font = face(weight)
        // Latin with its accents, and what joins and ends a line.
        var letters = Array("AZaz09 #@/·…–—‘’“”éüşğİıçñÅøßŁ−+".utf16)
        var glyphs = [CGGlyph](repeating: 0, count: letters.count)
        #expect(CTFontGetGlyphsForCharacters(font, &letters, &glyphs, letters.count), "\(weight)")
    }
    // What it lacks is drawn from another face, and not as an empty box.
    let regular = face(.regular)
    for lacking in ["◆", "✹", "→"] {
        let other = CTFontCreateForString(regular, lacking as CFString, CFRange(location: 0, length: 1))
        var letters = Array(lacking.utf16)
        var glyphs = [CGGlyph](repeating: 0, count: letters.count)
        #expect(CTFontGetGlyphsForCharacters(other, &letters, &glyphs, letters.count), "\(lacking)")
    }
}

/// `monospacedDigit()` asks the face for figures of one width.
@Test func theFacesFiguresLineUp() {
    let tabular: [[CFString: Int]] = [[
        kCTFontFeatureTypeIdentifierKey: kNumberSpacingType,
        kCTFontFeatureSelectorIdentifierKey: kMonospacedNumbersSelector,
    ]]
    for weight in weights {
        let plain = face(weight)
        let descriptor = CTFontDescriptorCreateCopyWithAttributes(
            CTFontCopyFontDescriptor(plain), [kCTFontFeatureSettingsAttribute: tabular] as CFDictionary)
        let font = CTFontCreateWithFontDescriptor(descriptor, 17, nil)
        #expect(abs(width("111", font) - width("000", font)) < 0.01, "\(weight)")
        #expect(abs(width("17:45", font) - width("00:08", font)) < 0.01, "\(weight)")
        // Its own figures don't, so the feature is what does it.
        #expect(width("111", plain) < width("000", plain) - 1, "\(weight)")
    }
}

/// What a machine reads is in the system's monospaced face, in the sans's
/// place too: that has none, and would be drawn as it is.
@MainActor @Test func whatAMachineReadsLinesUp() {
    let measures = Measures(.large)
    let width = { (text: String, font: Font) in
        NSHostingView(rootView: Text(verbatim: text).font(font)).fittingSize.width
    }
    for face in Typeface.allCases {
        #expect(width("iiiiii", measures.mono(face)) == width("MMMMMM", measures.mono(face)), "\(face)")
        #expect(width("iiiiii", measures.font(face)) < width("MMMMMM", measures.font(face)), "\(face)")
    }
}

/// A bot's words are read in the serif, a heading and bold ones too. A table
/// is in the sans, which has no italic.
@MainActor @Test func aBotsWordsAreSetToBeRead() throws {
    var environment = EnvironmentValues()
    environment.dynamicTypeSize = .large
    let measures = environment.measures
    let fonts = { (text: String, face: Typeface) -> [Font?] in
        let markup = Markup(text, .whole)
        guard case .line(let line)? = markup.blocks.first else { return [] }
        let ink = Ink(markup: markup, cards: [], environment: environment)
        return ink.words(line.pieces, in: face).runs.map(\.font)
    }
    #expect(fonts("words", .reading) == [measures.font(.reading)])
    #expect(fonts("**words**", .reading) == [measures.strong(.reading)])
    #expect(fonts("*words*", .reading) == [measures.font(.reading).italic()])
    #expect(fonts("*words*", .subheadline) == [measures.font(.subheadline)])
    #expect(fonts("**words**", .subheadline) == [measures.font(.subheadlineSemibold)])
    #expect(fonts("## words", .reading).last == measures.strong(.reading))
}

/// Where a hint wraps, its `@` goes with the words beside it.
@Test func aHintsAtNeverStandsAlone() {
    let space = "\u{A0}"
    #expect(Hint.ask("Travis").drawn(isLarge: false) == "Ask Travis · @\(space)another\(space)bot")
    #expect(Hint.ask("Travis").drawn(isLarge: true) == "Ask Travis")
    #expect(Hint.nameABot.drawn(isLarge: true) == "Name a bot with\(space)@")
    for hint in [Hint.ask("Travis"), .nameABot] {
        let drawn = hint.drawn(isLarge: false).replacing(space, with: " ")
        #expect(drawn == hint.shown(isLarge: false))
    }
}
