public import ForgeText
import Foundation

extension Proof {
    /// The made-up factory's.
    public static var demo: [Proof] {
        let picture = { Bundle.module.url(forResource: $0, withExtension: "png") }
        guard let after = picture("gift-cards-after") else { return [] }
        return [
            Proof(
                card: 97, title: "Gift cards", bot: "developer",
                words: "You can now buy a gift card on the shop's first page.",
                before: picture("gift-cards-before"), after: after,
                checks: [
                    Check("Bought a €25 card", isGood: true),
                    Check("Paid with it at the checkout", isGood: true),
                    Check("It arrived by email", isGood: true),
                ])
        ]
    }
}
