import ForgeStore
import ForgeText
import SwiftUI

struct ChatResultGroup: View {
    let store: FactoryStore
    let group: ChatResults.Group

    @Environment(Whereabouts.self) private var whereabouts

    var body: some View {
        VStack(alignment: .leading, spacing: Space.s) {
            ForEach(Array(group.results.enumerated()), id: \.element.card) { index, result in
                VStack(alignment: .leading, spacing: Space.m) {
                    if index == 0 || group.results[index - 1].bot != result.bot {
                        Who(name: inALine(result.bot), look: store.looks[result.bot], time: nil)
                    }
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
