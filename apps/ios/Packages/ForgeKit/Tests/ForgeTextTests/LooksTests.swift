import Repository
import Testing

@testable import ForgeText
@testable import ForgeWire

/// The terminal's outlines, six pixels wide: a top and feet. The apps' are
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
        let eyes = [String](repeating: "##.##.##", count: 2)
        #expect(written(shape.pixels) == head + eyes + under, "\(shape)")
    }
    #expect(Set(FaceShape.allCases.map(\.pixels)).count == 12)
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
    // The apps have a face of its own for each of the second twelve.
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

/// It's on what the bot said and did.
@Test func aBotYouDeletedKeepsItsFace() {
    let face = Face(shape: 3, hue: 4)
    let looks = Looks([], deleted: [DeletedBot(id: "qa", face: face)])
    #expect(looks["qa"] == Look(face))
}

/// The mockups show the faces the made-up factory sends, under the names its
/// bots had when they were drawn.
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
    let drawnAs = ["backend-developer": "developer", "tester": "qa", "code-reviewer": "reviewer"]
    #expect(acme.bots.count == 6)
    for bot in acme.bots {
        let name = drawnAs[bot.id] ?? bot.id
        let look = Look(Face(shape: bot.face.shape, hue: bot.face.hue))
        #expect(page.contains("face f-\(name) bot-\(look.hue)\""), "\(bot.id)")
        let start = try #require(css.range(of: "\n.f-\(name) {"))
        let rule = css[start.upperBound...].prefix { $0 != "}" }
        // A path for each tone, in rows of pixels, without the empty first and last.
        let drawn = rule.split(separator: "%3Cpath ").dropFirst().map { path in
            Set(path.matches(of: /M(\d+) (\d+)h(\d+)v1/).flatMap { run -> [String] in
                guard let x = Int(run.1), let y = Int(run.2), let wide = Int(run.3) else { return [] }
                return (x..<(x + wide)).map { "\($0) \(y + 1)" }
            })
        }
        let pixels = look.creature.pixels()
        let tones = [Creature.Ink.light, .body, .shade, .dark, .glint].map { ink in
            Set(pixels.indices.flatMap { y -> [String] in
                pixels[y].indices.filter { pixels[y][$0] == ink }.map { "\($0) \(y)" }
            })
        }
        #expect(drawn == tones, "\(bot.id)")
    }
}
