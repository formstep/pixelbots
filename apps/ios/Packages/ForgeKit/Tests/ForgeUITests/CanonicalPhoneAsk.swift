import SwiftUI
@testable import ForgeStore
@testable import ForgeText
@testable import ForgeUI

/// Canonical ask parts still have their exhaustive content and eligibility
/// checks. Navigation/tray proofs are separate in PhoneTray.
struct CanonicalPhoneAsk: View {
    let session: Session
    let store: FactoryStore
    let id: Int

    var body: some View {
        Group {
            if let ask = store.asks.value?.first(where: { $0.id == id }) {
                let seen = Seen(store, at: Moment(session.clock.now(), calendar: session.clock.calendar), isAway: session.reach != nil)
                let giving = Giving(ask, in: store)
                AskView(page: AskPage(ask, store.place(of: ask), store.leader, seen.moment).on(giving.way),
                        look: nil, talk: nil, isOn: !seen.isAway, giving: giving)
            } else {
                EmptyLine("This doesn't wait for you any more.")
            }
        }
        .modifier(KeptUp(store: store, needs: Need.ofAsks(in: store)))
        .watchesAnswers(of: store)
        .padding(.horizontal, Space.margin)
    }
}
