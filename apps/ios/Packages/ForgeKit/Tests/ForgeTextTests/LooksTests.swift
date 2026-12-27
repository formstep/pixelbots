import Repository
import Testing

@testable import ForgeText

/// The placeholders are the mockups' (docs/design/ios/ios.css): each pixel of
/// theirs is one here, and none more.
@Test func eachPlaceholderIsTheStylesheets() throws {
    let css = try Repository.text("docs/design/ios/ios.css")
    let inCss = css.matches(of: /\n\.f-([a-z-]+) \{[^}]* d='([^']+)'/)
    #expect(Set(inCss.map { String($0.1) }) == Set(Pixels.known.map(\.bot)))
    for found in inCss {
        var drawn = [[Bool]](
            repeating: [Bool](repeating: false, count: Pixels.width), count: Pixels.height)
        for run in found.2.matches(of: /M(\d)\s?(\d)h(\d)v1h-\d+z/) {
            guard let x = Int(run.1), let y = Int(run.2), let wide = Int(run.3) else { continue }
            for at in x..<(x + wide) { drawn[y][at] = true }
        }
        let shape = Pixels.known.first { $0.bot == String(found.1) }?.pixels
        #expect(shape?.rows == drawn, "\(found.1)")
    }
}

@Test func everyFaceHasTwoEyesThatAreHoles() {
    for (bot, shape) in Pixels.known {
        #expect(shape.rows.count == Pixels.height && shape.rows.allSatisfy { $0.count == Pixels.width })
        for row in 3...4 {
            #expect(shape.rows[row] == "XX.XX.XX".map { $0 == "X" }, "\(bot)")
        }
    }
    #expect(Pixels.ofBots == Looks(bots: ["developer"])["developer"]?.pixels)
}

@Test func aBotOutsideTheTableTakesTheNextShapeNobodyHas() {
    let shape = { (bots: [String], bot: String) in Looks(bots: bots)[bot]?.pixels }
    let known = Dictionary(uniqueKeysWithValues: Pixels.known.map { ($0.bot, $0.pixels) })
    // One that's in the table keeps its own, wherever it stands.
    let team = ["security", "lead", "developer", "ops"]
    #expect(shape(team, "lead") == known["lead"] && shape(team, "developer") == known["developer"])
    #expect(shape(team, "security") == known["mobile"] && shape(team, "ops") == known["qa"])
    // They repeat only once each is taken.
    let many = (1...20).map { "bot\($0)" }
    let shapes = many.compactMap { shape(many, $0) }
    #expect(shapes.count == 20)
    #expect(Set(shapes.prefix(9)).count == 9 && Set(shapes[9..<18]).count == 9)
    #expect(shape(team, "ghost") == nil)
}

@Test func aBotsHueIsTheMacsButInAMadeUpFactory() {
    let team = ["lead", "developer"]
    let sparks = Sparks(bots: team)
    #expect(team.allSatisfy { Looks(bots: team)[$0]?.hue == sparks[$0]?.hue })
    #expect(Looks(bots: team, hues: ["lead": .orchid])["lead"]?.hue == .orchid)
    #expect(Looks(bots: team, hues: ["lead": .orchid])["developer"]?.hue == sparks["developer"]?.hue)
}
