import Foundation
import SwiftUI
import Testing

@testable import ForgeText
@testable import ForgeUI

private let start = Date(timeIntervalSinceReferenceDate: 800_000_000)

/// Whenever it comes on screen, each change is shown when it happens, and
/// nothing lasts longer than it should.
@Test(arguments: [CreatureView.Life.awake, .working])
func aFaceChangesWhenItShould(_ life: CreatureView.Life) {
    for place in [0, 3, 23] {
        let times = CreatureTimes(life: life, place: place)
        for late in stride(from: 0, to: 26, by: 0.37) {
            let shown = Array(times.entries(from: start.addingTimeInterval(late), mode: .normal).prefix(20))
            for (one, next) in zip(shown, shown.dropFirst()) {
                #expect(one < next)
                let middle = one.addingTimeInterval(next.timeIntervalSince(one) / 2)
                #expect(times.moment(at: one) == times.moment(at: middle))
                // It may come on screen in the instant of a change.
                #expect(times.moment(at: one) != times.moment(at: next) || one == shown[0])
            }
        }
    }
}

/// Little and seldom: most of the time it only looks at you.
@Test func aFaceIsMostlyStill() {
    let still = { (life: CreatureView.Life) -> Double in
        let times = CreatureTimes(life: life, place: 0)
        let moments = (0..<5_000).map { times.moment(at: start.addingTimeInterval(Double($0) * 0.05)) }
        return Double(moments.count { $0 == .still }) / Double(moments.count)
    }
    #expect(still(.still) == 1)
    #expect(still(.awake) > 0.9)
    #expect(still(.working) > 0.6 && still(.working) < still(.awake))
    #expect(Array(CreatureTimes(life: .still, place: 0).entries(from: start, mode: .normal)) == [start])
}

@MainActor @Test func aCreaturesPixelIsWholeOnTheScreen() {
    for scale in [1.0, 2, 3] {
        for width in [16.0, 24, 32, 40, 64] {
            let pixel = CreatureView.pixel(across: width, scale: scale)
            #expect((pixel * scale).rounded() == pixel * scale)
            #expect(pixel * CGFloat(Creature.side) >= width)
        }
    }
}

/// On every screen the same: rounded up, one of 24 points was 32 on a screen
/// that isn't Retina, and stood on the words beside it.
@MainActor @Test func aFaceIsAsWideAsItsRoom() {
    for scale in [1.0, 2] {
        for pixel in [Pixel.name, Pixel.row, Pixel.page] {
            let width = CGFloat(Pixels.width) * pixel
            #expect(CreatureView.pixel(across: width, scale: scale) * CGFloat(Creature.side) == width)
        }
    }
    #expect(CGFloat(Pixels.width) * Pixel.row == Space.lead)
    #expect(CGFloat(Pixels.width) * Pixel.name < Desk.tile)
}
