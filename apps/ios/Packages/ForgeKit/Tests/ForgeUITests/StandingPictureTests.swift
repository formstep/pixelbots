import ForgeWire
import SwiftUI
import Testing
@testable import ForgeText
@testable import ForgeUI

/// State marks remain component proofs. The removed list of bot cards and
/// project columns is replaced by SimplePhone/PhoneWorkTests/StateMark.
extension Pictures {
    @Test func whatABotWorksOnGivesWayToHowItStands() throws {
        let line = SecondLineView(line: SecondLine(.status(.asksYou),
            what: .init(card: 40, title: String(repeating: "a long title ", count: 9))))
        let width: CGFloat = 402 - 2 * Phone.pageInset - Space.lead - Space.m
        let host = NSHostingView(rootView: line.frame(width: width).environment(\.dynamicTypeSize, .large))
        #expect(host.fittingSize == CGSize(width: width, height: Measures(.large).subheadline.line))
        let renderer = ImageRenderer(content: line.frame(width: width)
            .background(Paint.canvas).environment(\.colorScheme, .dark))
        renderer.scale = CGFloat(Drawn.scale)
        let drawn = try Drawn(#require(renderer.cgImage))
        let end = CGRect(x: width - 20, y: 0, width: 20, height: Measures(.large).subheadline.line)
        #expect(drawn.has(.text, in: end))
        #expect(drawn.has(.attention, .dark))
    }

    @Test func aMarkNeverPartsFromItsWord() throws {
        let size = DynamicTypeSize.large
        let line = Measures(size).subheadline.line
        let width = 402 - 2 * Phone.pageInset - Space.lead - Space.m
        for (word, paint, isWhole) in [(Stands.asksYou, Paint.attention, true), (.notStarting, .badSoft, false)] {
            let standing = Standing.of(.known(word))
            for bot in ["qa", "designer"] {
                let words = SecondLineView(line: SecondLine(.words(bot), .status(standing)))
                    .frame(width: width, alignment: .leading).background(Paint.canvas)
                    .environment(\.dynamicTypeSize, size).environment(\.colorScheme, .dark)
                let renderer = ImageRenderer(content: words)
                renderer.scale = CGFloat(Drawn.scale)
                let drawn = try Drawn(#require(renderer.cgImage))
                let mark = try #require(drawn.rows(of: paint, .dark))
                let word = try #require(drawn.rows(of: .text, .dark))
                let middle = (mark.lowerBound + mark.upperBound) / 2
                #expect(word.lowerBound < middle && middle - word.lowerBound < line)
                #expect(!isWhole || word.upperBound - word.lowerBound < line)
            }
        }
    }

    @Test func aMarkStandsInTheMiddleOfTheSmallLetters() throws {
        for (mark, tone, paints) in [
            (Standing.Mark.asks, Standing.Tone.good, (Paint.good, Paint.muted)),
            (.works, .good, (.good, .muted)), (.warns, .bad, (.bad, .text)),
            (.goes, .good, (.good, .muted)), (.stopped, .bad, (.bad, .text)),
            (.failed, .bad, (.badSoft, .text)),
        ] {
            // ImageRenderer cannot capture the live platform layer. Draw its
            // first frame for alignment, as in the full-page mark tests.
            let words = SecondLineView(line: SecondLine(.status(Standing(mark, "zzz", tone))))
                .environment(\.heldStep, 0)
                .fixedSize().padding(Space.s).background(Paint.canvas)
                .environment(\.dynamicTypeSize, .large).environment(\.colorScheme, .dark)
            let renderer = ImageRenderer(content: words)
            renderer.scale = CGFloat(Drawn.scale)
            let drawn = try Drawn(#require(renderer.cgImage))
            let middle = { (paint: Paint) in
                let rows = try #require(drawn.rows(of: paint, .dark))
                return (rows.lowerBound + rows.upperBound) / 2
            }
            #expect(try abs(middle(paints.0) - middle(paints.1)) <= 0.5, "\(mark)")
        }
    }
}
