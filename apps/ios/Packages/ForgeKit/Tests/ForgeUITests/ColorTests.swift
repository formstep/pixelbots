import Foundation
import Repository
import SwiftUI
import Testing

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

@Test func theColorsAreDesignMds() throws {
    var seen: [String] = []
    for row in try rows(after: "## Color", until: "**What a color means") {
        let roles = names(row[0])
        // `stage`, `on-stage` are one row and the same in both.
        let isStage = roles.first == "stage"
        let dark = names(row[1])
        let light = isStage ? dark : names(row[2])
        for (role, hexes) in zip(roles, zip(dark, light)) {
            let paint = try #require(Paint(rawValue: role), "\(role)")
            let hex = { (value: UInt32) in "#" + String(format: "%06X", value) }
            #expect(hex(paint.values.dark) == hexes.0, "\(role), dark")
            #expect(hex(paint.values.light) == hexes.1, "\(role), light")
            seen.append(role)
        }
    }
    #expect(Set(seen) == Set(Paint.allCases.map(\.rawValue)))
    #expect(seen.count == Paint.allCases.count)
}

/// WCAG's contrast of what the code has.
private func contrast(_ a: UInt32, _ b: UInt32) -> Double {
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
    // Grounds and the hairline have none of their own.
    let without: Set<Paint> = [.canvas, .panel, .raised, .rule, .stage]
    #expect(checked == Set(Paint.allCases).subtracting(without))
}

@Test func aColorIsDrawnAsItsValue() {
    var environment = EnvironmentValues()
    environment.colorScheme = .dark
    let dark = Paint.accent.resolve(in: environment).resolve(in: environment)
    #expect(abs(dark.red - 0xD9 / 255) < 0.002 && abs(dark.blue - 0x5B / 255) < 0.002)
    environment.colorScheme = .light
    let light = Paint.accent.resolve(in: environment).resolve(in: environment)
    #expect(abs(light.red - 0x85 / 255) < 0.002 && abs(light.green - 0x53 / 255) < 0.002)
}

@Test func theSymbolsAreDesignMdsAndThisSystemsOwn() throws {
    let design = try Repository.text("apps/ios/DESIGN.md")
    for symbol in Symbol.allCases {
        #expect(design.contains("`\(symbol.rawValue)`"), "\(symbol)")
        #expect(NSImage(systemSymbolName: symbol.rawValue, accessibilityDescription: nil) != nil)
    }
}

@Test func whatGrowsWithTheTextIsTheStylesheets() throws {
    let css = try Repository.text("docs/design/ios/ios.css")
    let sizes: [(DynamicTypeSize, String)] = [
        (.large, ":root {"), (.xxxLarge, "[data-size=\"xxxl\"]"),
        (.accessibility3, "[data-size=\"ax3\"]"), (.accessibility5, "[data-size=\"ax5\"]"),
    ]
    for (size, block) in sizes {
        let start = try #require(css.range(of: block))
        let rest = css[start.upperBound...]
        let text = String(rest[..<(try #require(rest.firstIndex(of: "}")))])
        let points = { (name: String) throws -> CGFloat in
            let found = try #require(text.range(of: "--\(name): "))
            return CGFloat(try #require(Double(text[found.upperBound...].prefix { $0.isNumber })))
        }
        let measures = Measures(size)
        #expect(measures.lead == (try points("lead")), "\(size)")
        #expect(measures.leadSize == (try points("lead-size")), "\(size)")
        #expect(measures.line == (try points("line")), "\(size)")
        #expect(measures.subSize == (try points("subheadline")), "\(size)")
    }
    #expect(Measures(.xSmall).lead == 48)
    #expect(Measures(.accessibility1).lead == 56)
}
