#if os(macOS)
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// A work page leads on to its project and bot without replacing the
/// navigation stack, so Back returns to this same piece of work.
struct DeskWorkMetadata: View {
    let session: Session
    let store: FactoryStore
    let card: CardInfo
    let result: ResultInfo?

    @Environment(Whereabouts.self) private var whereabouts

    private var bot: String? {
        if let bot = result?.bot ?? card.run?.bot { return bot }
        if case .bot(let bot) = card.assignee { return bot }
        return nil
    }

    var body: some View {
        Flowing {
            if result == nil {
                HStack(spacing: Space.xs) {
                    if card.state == .working {
                        StateMark(standing: .working).accessibilityHidden(true)
                    }
                    Text(verbatim: card.state?.word ?? inALine(card.shownIn.name))
                }
            }
            if let project = card.project {
                if store.projects.value?.contains(where: { $0.name == project }) == true {
                    Button { whereabouts.push(.project(project)) } label: {
                        Text(verbatim: inALine(project)).underline().fontWeight(.semibold)
                    }
                    .buttonStyle(.plain).foregroundStyle(Paint.text)
                } else {
                    Text(verbatim: inALine(project))
                }
            }
            Text(verbatim: session.moment.heading(result?.atMs ?? card.updatedAtMs))
            if let bot {
                HStack(spacing: Space.xs) {
                    FaceView(look: store.looks[bot], pixel: Pixel.name)
                    if store.team.contains(where: { $0.id == bot }) {
                        Button { whereabouts.push(.bot(bot)) } label: {
                            Text(verbatim: inALine(bot)).underline().fontWeight(.semibold)
                        }
                        .buttonStyle(.plain).foregroundStyle(Paint.text)
                    } else {
                        Text(verbatim: inALine(bot))
                    }
                }
            }
        }
        .type(.footnote).foregroundStyle(Paint.muted)
    }
}
#endif
