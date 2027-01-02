import Foundation
import Repository
import SwiftUI
import Testing

@testable import ForgeText
@testable import ForgeUI

/// The tables of apps/ios/DESIGN.md: each row's cells, without backquotes.
private func rows(after heading: String, until next: String) throws -> [[String]] {
    let design = try Repository.text("apps/ios/DESIGN.md")
    let start = try #require(design.range(of: heading))
    let rest = design[start.upperBound...]
    let end = try #require(rest.range(of: next))
    return rest[..<end.lowerBound].split(separator: "\n").filter { $0.hasPrefix("| `") }.map {
        $0.split(separator: "|").map { $0.trimmingCharacters(in: .whitespaces) }
    }
}

private func names(_ cell: String) -> [String] {
    cell.matches(of: /`([^`]+)`/).map { String($0.1) }
}

/// A color as DESIGN.md writes it: `#181818`, or "white at 24%".
private func written(_ hex: UInt32, _ cover: Double) -> String {
    guard cover < 1 else { return "#" + String(format: "%06X", hex) }
    let name = [0xFFFFFF: "white", 0: "black"][hex] ?? "?"
    return "\(name) at \(Int((cover * 100).rounded()))%"
}

@Test func darkComposerStandsApartFromTheCanvas() {
    let surface = Paint.panel.values.dark
    #expect(contrast(Paint.edge.values.dark, Paint.canvas.values.dark) >= 3)
    #expect(contrast(Paint.edge.values.dark, surface) >= 3)
    #expect(contrast(Paint.promptHint.values.dark, surface) >= 4.5)
    // The native glass over chat can be lighter than the solid fallback.
    #expect(contrast(Paint.promptHint.values.dark, 0x3F3F3F) >= 4.5)
}

@Test func theColorsAreDesignMds() throws {
    var seen: [String] = []
    for row in try rows(after: "## Colors", until: "**What a color means") {
        let roles = names(row[0])
        // `stage`, `on-stage` are one row and the same in both.
        let cells = { (cell: String) in names(cell).isEmpty ? [cell] : names(cell) }
        let dark = cells(row[1])
        let light = row[2] == "the same" ? dark : cells(row[2])
        try #require(dark.count == roles.count && light.count == roles.count, "\(row)")
        for (role, said) in zip(roles, zip(dark, light)) {
            let paint = try #require(Paint(rawValue: role), "\(role)")
            #expect(written(paint.values.dark, paint.cover.dark) == said.0, "\(role), dark")
            #expect(written(paint.values.light, paint.cover.light) == said.1, "\(role), light")
            seen.append(role)
        }
    }
    #expect(Set(seen) == Set(Paint.allCases.map(\.rawValue)))
    #expect(seen.count == Paint.allCases.count)
}

@Test func launchMatchesTheDarkCanvas() throws {
    struct Catalog: Decodable {
        struct Swatch: Decodable {
            struct Color: Decodable { let components: [String: String] }
            let color: Color
            let appearances: [[String: String]]?
        }
        let colors: [Swatch]
    }
    let catalog = try Repository.json(
        Catalog.self, "apps/ios/App/Assets.xcassets/LaunchGround.colorset/Contents.json")
    let night = try #require(catalog.colors.first {
        $0.appearances?.contains(["appearance": "luminosity", "value": "dark"]) == true
    })
    let components = night.color.components
    for (channel, shift) in [("red", 16), ("green", 8), ("blue", 0)] {
        let value = try #require(components[channel].flatMap(Double.init))
        #expect(UInt32((value * 255).rounded()) == (Paint.canvas.values.dark >> shift) & 0xff)
    }
    #expect(components["alpha"].flatMap(Double.init) == 1)
}

/// WCAG's contrast of what the code has.
func contrast(_ a: UInt32, _ b: UInt32) -> Double {
    let light = { (hex: UInt32) -> Double in
        let part = { (shift: UInt32) -> Double in
            let c = Double(hex >> shift & 0xFF) / 255
            return c <= 0.04045 ? c / 12.92 : pow((c + 0.055) / 1.055, 2.4)
        }
        return 0.2126 * part(16) + 0.7152 * part(8) + 0.0722 * part(0)
    }
    let (high, low) = (max(light(a), light(b)), min(light(a), light(b)))
    return (high + 0.05) / (low + 0.05)
}

@Test func theContrastIsWhatDesignMdSaysAndEnough() throws {
    let table = try rows(after: "**Contrast, measured**", until: "**Only `text`")
    var checked = Set<Paint>()
    for row in table {
        let roles = names(row[0])
        let paint = try #require(Paint(rawValue: roles[0]))
        let least = row[0].contains("needs 3") ? 3.0 : 4.5
        let numbers = row.dropFirst().map { Double($0) }
        // Either on one ground (dark, light), or on the canvas and a panel.
        let grounds: [(Paint, Bool)] =
            if let ground = roles.dropFirst().first {
                [
                    (try #require(Paint(rawValue: ground)), true),
                    (try #require(Paint(rawValue: ground)), false),
                ]
            } else {
                [(.canvas, true), (.panel, true), (.canvas, false), (.panel, false)]
            }
        let said = numbers.compactMap(\.self)
        try #require(said.count == grounds.count, "\(row)")
        for ((ground, isDark), said) in zip(grounds, said) {
            let (over, under) = (paint.values, ground.values)
            let found = isDark ? contrast(over.dark, under.dark) : contrast(over.light, under.light)
            #expect(abs(found - said) < 0.006, "\(paint) on \(ground)")
            #expect(found >= least, "\(paint) on \(ground)")
        }
        checked.insert(paint)
    }
    // Grounds have none of their own, and the prompt is found without its
    // outline.
    let without: Set<Paint> = [.canvas, .panel, .raised, .field, .fieldEdge, .stage, .shade]
    #expect(checked == Set(Paint.allCases).subtracting(without))
}

@Test func aColorIsDrawnAsItsValue() {
    var environment = EnvironmentValues()
    let drawn = { (paint: Paint, scheme: ColorScheme) in
        environment.colorScheme = scheme
        return paint.resolve(in: environment).resolve(in: environment)
    }
    for scheme in [ColorScheme.dark, .light] {
        let grey = drawn(.shade, scheme)
        #expect(abs(grey.red - grey.green) < 0.002 && abs(grey.green - grey.blue) < 0.002)
    }
    let dark = drawn(.botSky, .dark)
    #expect(abs(dark.red - 0x7F / 255) < 0.002 && abs(dark.blue - 0xE0 / 255) < 0.002)
    let light = drawn(.botSky, .light)
    #expect(abs(light.red - 0x1B / 255) < 0.002 && abs(light.green - 0x65 / 255) < 0.002)
    #expect(dark.opacity == 1)
    #expect(abs(drawn(.fieldEdge, .dark).opacity - 0.24) < 0.002)
    #expect(abs(drawn(.fieldEdge, .light).opacity - 0.18) < 0.002)
}

/// The icons are DESIGN.md's by name (IconTests has what each is in its
/// font), and what the system draws is this system's own.
@Test func theSymbolsAreDesignMdsAndThisSystemsOwn() throws {
    let design = try Repository.text("apps/ios/DESIGN.md")
    for symbol in Symbol.allCases {
        #expect(design.contains("`\(symbol.rawValue)`"), "\(symbol)")
    }
    for symbol in SystemSymbol.allCases {
        #expect(design.contains("`\(symbol.rawValue)`"), "\(symbol)")
        #expect(NSImage(systemSymbolName: symbol.rawValue, accessibilityDescription: nil) != nil)
    }
}

/// Every space and shape of DESIGN.md is in the code by its number, and the
/// code has no other.
@Test func theSpacesAndShapesAreDesignMds() throws {
    let code: [String: CGFloat] = [
        "space-xs": Space.xs, "space-s": Space.s, "space-m": Space.m, "space-l": Space.l,
        "space-xl": Space.xl, "space-2xl": Space.xxl, "space-3xl": Space.xxxl,
        "margin": Space.margin, "lead": Space.lead, "hang": Space.hang, "line": Measures(.large).line,
        "tap": Space.tap, "control": Space.control, "r-box": Corner.box,
        "r-picture": Corner.picture, "r-bubble": Corner.bubble, "r-field": Corner.field,
        "hair": Space.hair,
    ]
    let table = try rows(after: "## Space and shape", until: "- **Rhythm:**")
    let design = try table.map { row in
        (try #require(names(row[0]).first), CGFloat(try #require(Double(row[1]))))
    }
    #expect(design.count == code.count)
    for (name, points) in design {
        #expect(code[name] == points, "\(name)")
    }
    // The list above can't tell of a number that was added beside it.
    let source = try Repository.text(
        "apps/ios/Packages/ForgeKit/Sources/ForgeUI/Tokens.swift")
    let numbers = { (name: String) throws -> Int in
        let start = try #require(source.range(of: "enum \(name) {"))
        let rest = source[start.upperBound...]
        return rest[..<(try #require(rest.range(of: "\n}")).lowerBound)]
            .matches(of: /static let/).count
    }
    // `line` grows, so it's in `Measures`.
    #expect(try numbers("Space") + numbers("Corner") + 1 == design.count)
}

/// The numbers of a selector in the mockups' stylesheet, which may have it
/// more than once.
private struct Rule {
    let text: String

    init(_ selector: String) throws {
        let css = try Repository.text("docs/design/ios/ios.css")
        let rules = css.ranges(of: "\n\(selector) {")
        try #require(!rules.isEmpty, "\(selector)")
        text = rules.map { css[$0.upperBound...].prefix { $0 != "}" } }.joined()
    }

    /// The first number after `name:`; of `17px/22px` both.
    func points(_ name: String) throws -> [CGFloat] {
        let found = try #require(text.range(of: " \(name): "), "\(name)")
        let value = text[found.upperBound...].prefix { $0 != ";" }
        return value.matches(of: /([0-9.]+)px/).compactMap { Double($0.1).map { CGFloat($0) } }
    }
}

@Test func whatGrowsWithTheTextIsTheStylesheets() throws {
    let sizes: [(DynamicTypeSize, String)] = [
        (.large, ":root"), (.xxxLarge, "[data-size=\"xxxl\"]"),
        (.accessibility3, "[data-size=\"ax3\"] "), (.accessibility5, "[data-size=\"ax5\"] "),
    ]
    for (size, selector) in sizes {
        let rule = try Rule(selector)
        let measures = Measures(size)
        #expect(try [measures.leadSize] == rule.points("--lead-size"), "\(size)")
        #expect(try [measures.line] == rule.points("--line"), "\(size)")
        for (scale, name) in [
            (measures.largeTitle, "largetitle"), (measures.title1, "title1"),
            (measures.title2, "title2"), (measures.body, "body"),
            (measures.callout, "callout"), (measures.subheadline, "subheadline"),
            (measures.footnote, "footnote"), (measures.caption, "caption"),
            (measures.scale(.reading), "reading"),
        ] {
            #expect(try [scale.size, scale.line] == rule.points("--\(name)"), "\(name), \(size)")
        }
    }
    #expect(Measures(.xSmall).leadSize == 30)
    #expect(Measures(.accessibility1).leadSize == 40)
}

@Test func whatDoesntGrowIsTheStylesheets() throws {
    #expect(try Rule(".unread").points("width") == [Fixed.unread])
    let elsewhere = try Rule(".elsewhere")
    #expect(try elsewhere.points("width") == [Fixed.elsewhere])
    #expect(try elsewhere.points("height") == [Fixed.elsewhere])
    #expect(try Rule(".field-button .disc").points("width") == [Fixed.disc])
    #expect(try Rule(".tabs .tab").points("width") == [Fixed.tab])
    let count = try Rule(".tab .count")
    #expect(try count.points("left") + count.points("top") == [Fixed.tabCount.width, Fixed.tabCount.height])
    #expect(try count.points("min-width") + count.points("height") == [Fixed.count, Fixed.count])
    #expect(try count.points("padding") == [Fixed.countSides])
    #expect(try Rule(":root").points("--lead") == [Space.lead])
    #expect(try Rule(".faces").points("--lead") == [Fixed.botLead])
    let dot = try Rule(".tabs .tab .unread")
    #expect(try dot.points("left") + dot.points("top") == [Fixed.tabDot.width, Fixed.tabDot.height])
    let mark = try Rule(".appmark")
    #expect(try mark.points("width") + mark.points("border-radius") == [Fixed.mark, Fixed.markCorner])
    #expect(try Rule(".big-symbol").points("font-size") == [Fixed.aloneSymbol])
    #expect(try Rule(".paste-field").points("min-height") == [Fixed.codeField])
    let finder = try Rule(".finder")
    #expect(try finder.points("width") + finder.points("height") == [Fixed.finder, Fixed.finder])
    #expect(finder.text.contains("border-radius: var(--r-picture)"))
    let corner = try Rule(".finder .corner")
    #expect(try corner.points("width") + corner.points("border") == [Fixed.finderMark, Fixed.finderLine])
    #expect(try Rule(".finder .corner.a").points("left") == [Fixed.finderInset])
    #expect(try Rule(".button .sym").text.contains("font-size: \(Fixed.buttonSymbol)em"))
    // A face stands still as the text grows, but beside a name.
    for (selector, pixel) in [
        (".face", Pixel.name), (".tab .face", Pixel.tab),
        (".row-lead .face, .ask-head .face", Pixel.row), (".faces .row-lead .face", Pixel.list),
        (".page-head .face", Pixel.page),
    ] {
        #expect(try Rule(selector).points("--px") == [pixel], "\(selector)")
        #expect(pixel == pixel.rounded())
    }
    #expect(try Rule(".facts").text.contains("grid-template-columns: \(Fixed.factName)em 1fr"))
}

/// The mockups' faces have the hues the app gives them.
@Test(arguments: [
    ("lead", Hue.sky), ("developer", .lime), ("mobile", .teal), ("qa", .rose), ("reviewer", .orchid),
    ("designer", .violet), ("writer", .ice), ("support", .moss), ("retro-bot", .plum),
])
func theMockupsFacesHaveTheAppsColors(bot: String, hue: Hue) throws {
    let body = String(CreatureTones(hue).body, radix: 16, uppercase: true)
    #expect(try Rule(".f-\(bot)").text.contains("fill='%23\(body)'"))
}

/// A size or a color belongs in the tokens: a view has none of its own.
@Test func noViewHasANumberOfItsOwn() throws {
    let files = try Repository.swift(under: "apps/ios/Packages/ForgeKit/Sources/ForgeUI")
    let own = /(padding|spacing|width|height|cornerRadius|lineSpacing|size)\(?[^\n]*[:,] ?-?([1-9][0-9]*|0\.5)\)/
    for (path, text) in files where !["Tokens.swift", "Paint.swift"].contains(path) {
        for line in text.split(separator: "\n") {
            #expect(line.firstMatch(of: own) == nil, "\(path): \(line)")
            #expect(!line.contains("Color(") && !line.contains("0x"), "\(path): \(line)")
        }
    }
}
