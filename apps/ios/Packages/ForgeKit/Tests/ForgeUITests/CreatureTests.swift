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

/// On no screen does a face leave its room, or it stands on the words beside
/// it: rounded up, one of 24 points was 32 on a screen that isn't Retina.
@MainActor @Test func aFacesPixelIsWholeOnTheScreenAndTheFaceInItsRoom() {
    for scale in [1.0, 2, 3] {
        for pixel in [Pixel.name, Pixel.row, Pixel.list, Pixel.page] {
            let room = CGFloat(Pixels.width) * pixel
            let one = CreatureView.pixel(across: room, scale: scale)
            #expect((one * scale).rounded() == one * scale)
            let wide = one * CGFloat(Creature.side)
            // The list's alone isn't a whole number of a phone's pixels.
            #expect(pixel == Pixel.list ? wide <= room && wide > Space.lead - 1 : wide == room)
        }
    }
    #expect(CGFloat(Pixels.width) * Pixel.row == Space.lead)
    #expect(CGFloat(Pixels.width) * Pixel.list == Fixed.botLead)
    #expect(CGFloat(Pixels.width) * Pixel.name < Desk.tile)
}

/// On every screen the same: rounded up, one of 24 points was 32 on a screen
/// that isn't Retina, and stood on the words beside it.
@Test func aFaceIsAsWideAsItsRoom() {
    for scale in [1.0, 2] {
        for pixel in [Pixel.name, Pixel.row, Pixel.page] {
            let width = CGFloat(Pixels.width) * pixel
            #expect(CreatureView.pixel(across: width, scale: scale) * CGFloat(Creature.side) == width)
        }
    }
    #expect(CGFloat(Pixels.width) * Pixel.row == Space.lead)
    #expect(CGFloat(Pixels.width) * Pixel.name < Desk.tile)
}
