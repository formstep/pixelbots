import ForgeStore
import ForgeText
import SwiftUI

/// How much is used of the limit that's nearest its end, beside the phone's
/// menu. It opens Used, and isn't there until the Mac has said it.
struct PhoneLimit: View {
    let session: Session

    @Environment(Whereabouts.self) private var whereabouts

    var body: some View {
        if let line {
            Button { whereabouts.push(.used) } label: {
                UsedRing(percent: line.percent, isNearlyUsed: line.standing != nil, isInBar: true)
                    .frame(minWidth: Space.tap, minHeight: Space.tap)
                    .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityLabel(Text(verbatim: "Limit: \(line.spoken)"))
        }
    }

    private var line: LimitsPart.Line? {
        LimitsPart.nearest(
            LimitsPart.all(
                session.limits.value, problem: session.limits.problem, runs: [],
                isAway: session.reach != nil, at: Moment(session.clock.now(), calendar: session.clock.calendar)).flatMap(\.lines))
    }
}
