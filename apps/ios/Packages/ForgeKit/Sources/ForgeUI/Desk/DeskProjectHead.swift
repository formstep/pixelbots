#if os(macOS)
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

struct DeskProjectHead: View {
    let store: FactoryStore
    let name: String
    @Environment(Whereabouts.self) private var whereabouts

    var body: some View {
        let project = store.projects.value?.first { $0.name == name }
        VStack(alignment: .leading, spacing: Space.xs) {
            HStack(spacing: Space.s) {
                Text(verbatim: inALine(name)).type(.title1).foregroundStyle(Paint.text)
                    .accessibilityAddTraits(.isHeader)
                ForEach(project?.bots ?? [], id: \.self) { bot in
                    Button { whereabouts.push(.bot(bot)) } label: {
                        FaceView(look: store.looks[bot], pixel: Pixel.name)
                    }
                    .buttonStyle(.plain).help(Text(verbatim: inALine(bot)))
                    .accessibilityLabel(Text(verbatim: inALine(bot)))
                }
                Spacer(minLength: 0)
            }
            if let project, !project.about.isEmpty {
                Text(verbatim: DeskProjectWords.firstSentence(project.about))
                    .type(.body).foregroundStyle(Paint.muted)
            }
        }
        .padding(.top, Space.l)
        .padding(.bottom, Space.xxl)
    }
}
#endif
