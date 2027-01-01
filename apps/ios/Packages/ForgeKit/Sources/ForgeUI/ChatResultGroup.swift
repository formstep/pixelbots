import ForgeStore
import ForgeText
import SwiftUI

struct ChatResultGroup: View {
    let store: FactoryStore
    let group: ChatResults.Group
    let moment: Moment

    @Environment(Whereabouts.self) private var whereabouts

    var body: some View {
        VStack(alignment: .leading, spacing: Space.xxl) {
            ForEach(group.results, id: \.card) { result in
                VStack(alignment: .leading, spacing: Space.m) {
                    Who(name: inALine(result.bot), look: store.looks[result.bot],
                        time: moment.clock(result.doneAtMs ?? result.atMs))
                        .padding(.top, Space.s)
                    ChatResultBubble(store: store, result: result)
                }
            }
            if group.more > 0 {
                Button { whereabouts.push(.projectResults(group.project)) } label: {
                    Text(verbatim: "\(group.more) more in \(inALine(group.project))")
                        .type(.subheadlineSemibold).foregroundStyle(Paint.muted)
                        .frame(minHeight: Space.tap)
                }
                .buttonStyle(.plain).hovered()
            }
        }
    }
}
