import Repository
import Testing

@testable import ForgeText
@testable import ForgeWire

/// The terminal's outlines, six pixels wide: a top and feet. The phone's are
/// the same, eight wide, with one more row over the eyes.
private let inTheTerminal: [(shape: FaceShape, top: String, feet: String)] = [
    (.robot, "######", "##..##"), (.hound, "#....#", "##..##"), (.mouse, "##..##", ".#..#."),
    (.cat, "#....#", ".####."), (.block, "######", ".####."), (.squid, ".####.", "#....#"),
    (.bear, "##..##", "######"), (.fox, "##..##", "..##.."), (.chick, ".####.", ".#..#."),
    (.dome, ".####.", "######"), (.bug, ".#..#.", ".####."), (.beetle, ".#..#.", "##..##"),
]

private let tops = [
    "######": ["........", "########"], ".####.": ["..####..", ".######."],
    "##..##": ["##....##", "##....##"], "#....#": ["#......#", "##....##"],
    ".#..#.": [".#....#.", ".#....#."],
]

private let feet = [
    "######": "########", ".####.": ".######.", "##..##": "##....##", "#....#": "#......#",
    ".#..#.": ".#....#.", "..##..": "...##...",
]

private func written(_ pixels: Pixels) -> [String] {
    pixels.rows.map { String($0.map { $0 ? "#" : "." }) }
}

@Test func eachShapeIsTheTerminals() {
    #expect(inTheTerminal.map(\.shape) == FaceShape.allCases)
    for (shape, top, foot) in inTheTerminal {
        let head = (tops[top] ?? []) + ["########"]
        let under = ["########", feet[foot] ?? ""]
        for (eyes, row) in [
            (Eyes.open, "##.##.##"), (.leftClosed, "#####.##"), (.rightClosed, "##.#####"),
        ] {
            #expect(written(shape.pixels(eyes)) == head + [row, row] + under, "\(shape), \(eyes)")
        }
    }
    #expect(Set(FaceShape.allCases.map { $0.pixels() }).count == 12)
}

/// The numbers are forged's: it says in crates/forge-proto which is which.
@Test func theNumbersAreForgeds() throws {
    let source = try Repository.text("crates/forge-proto/src/methods.rs")
    let start = try #require(source.range(of: "pub struct Face {"))
    let fields = source[start.upperBound...].prefix { $0 != "}" }.replacing("///", with: " ")
    let lists = fields.matches(of: /0 to 11:([^.]+)\./).map {
        $0.1.split { !$0.isLetter }.map(String.init)
    }
    #expect(lists == [FaceShape.allCases.map { "\($0)" }, Hue.allCases.map { "\($0)" }])
}

@Test func aNumberFromANewerForgeIsTakenModulo() {
    #expect(Look(Face(shape: 3, hue: 4)) == Look(shape: .cat, hue: .lime))
    #expect(Look(Face(shape: 11, hue: 11)) == Look(shape: .beetle, hue: .lilac))
    #expect(Look(Face(shape: 24, hue: 25)) == Look(shape: .robot, hue: .violet))
    #expect(Look(Face(shape: .max, hue: .max)).hue == .rose)
    // The Mac app has a creature of its own for each of the second twelve.
    let ghost = Look(Face(shape: 12, hue: 0))
    #expect(ghost.shape == .robot && ghost.creature == Creature.all[12])
}

@Test func aBotHasTheFaceTheMacSends() {
    let bot = { (id: String, shape: UInt, hue: UInt) in
        BotInfo(id: id, name: id, description: "", face: Face(shape: shape, hue: hue))
    }
    let looks = Looks([bot("lead", 9, 8), bot("qa", 9, 8)])
    #expect(looks["lead"] == Look(shape: .dome, hue: .straw))
    #expect(looks["qa"] == looks["lead"], "it isn't the phone's to tell them apart")
    #expect(looks["ghost"] == nil)
}

/// The mockups show the faces the made-up factory sends.
@Test func theMockupsHaveTheMadeUpFactorysFaces() throws {
    struct Factory: Decodable {
        struct Bot: Decodable {
            struct Face: Decodable { var shape, hue: UInt }
            var id: String
            var face: Face
        }
        var bots: [Bot]
        enum CodingKeys: String, CodingKey { case bots = "bot.list" }
    }
    let acme = try Repository.json(
        Factory.self, "apps/ios/Packages/ForgeKit/Sources/ForgeDemo/Factories/acme.json")
    let css = try Repository.text("docs/design/ios/ios.css")
    let page = try Repository.text("docs/design/ios/bots.html")
    #expect(acme.bots.count == 6)
    for bot in acme.bots {
        let look = Look(Face(shape: bot.face.shape, hue: bot.face.hue))
        #expect(page.contains("face f-\(bot.id) bot-\(look.hue)\""), "\(bot.id)")
        let start = try #require(css.range(of: "\n.f-\(bot.id) {"))
        let rule = css[start.upperBound...].prefix { $0 != "}" }
        var drawn = [[Bool]](
            repeating: [Bool](repeating: false, count: Pixels.width), count: Pixels.height)
        for run in rule.matches(of: /M(\d) (\d)h(\d)v1h-\d+z/) {
            guard let x = Int(run.1), let y = Int(run.2), let wide = Int(run.3) else { continue }
            for at in x..<(x + wide) { drawn[y][at] = true }
        }
        #expect(look.shape.pixels().rows == drawn, "\(bot.id)")
    }
}
