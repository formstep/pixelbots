import Testing

@testable import ForgeText

@Test func thereIsAFineFaceForEveryShapeAndAsManyMore() {
    #expect(Creature.all.count == 2 * FaceShape.allCases.count)
    let outlines = Creature.all.map { $0.pixels().map { $0.map { $0 != nil } } }
    #expect(Set(outlines).count == Creature.all.count, "told apart without color or mouth")
    for (shape, creature) in zip(FaceShape.allCases, Creature.all) {
        #expect(Look(shape: shape, hue: .sky).creature == creature)
    }
}

/// The first twelve are what they were, only finer: in the middle of every
/// pixel a face had, but for its eyes, there's one now.
@Test func theFirstTwelveKeepTheirOutline() {
    for (shape, creature) in zip(FaceShape.allCases, Creature.all) {
        let fine = creature.pixels()
        for (y, row) in shape.pixels(.open).rows.enumerated() where y != 3 && y != 4 {
            for (x, isDrawn) in row.enumerated() {
                let four = [(0, 0), (1, 0), (0, 1), (1, 1)].map { fine[1 + 2 * y + $0.1][2 * x + $0.0] }
                #expect(four.contains { $0 != nil } == isDrawn, "\(shape) at \(x), \(y)")
            }
        }
    }
}

@Test func aFineFaceStaysInItsPlaceWhateverItDoes() {
    for (number, creature) in Creature.all.enumerated() {
        let still = creature.pixels()
        for moment in Creature.Moment.allCases {
            let pixels = creature.pixels(moment)
            #expect(pixels.count == Creature.side && pixels.allSatisfy { $0.count == Creature.side })
            // Under its ears nothing but its eyes and mouth changes.
            for y in 5..<Creature.side {
                for x in 0..<Creature.side {
                    #expect((pixels[y][x] == nil) == (still[y][x] == nil), "\(number), \(moment)")
                }
            }
        }
    }
}
