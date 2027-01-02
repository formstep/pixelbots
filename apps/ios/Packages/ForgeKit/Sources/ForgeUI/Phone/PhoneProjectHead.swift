import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

struct PhoneProjectHead: View {
    let project: ProjectInfo
    let seen: Seen

    var body: some View {
        ViewThatFits(in: .horizontal) {
            HStack(spacing: Space.s) {
                title
                    .fixedSize(horizontal: true, vertical: false)
                Spacer(minLength: Space.s)
                faces
            }
            VStack(alignment: .leading, spacing: Space.s) {
                title
                PhoneStrip { faces }
            }
        }
        // project.list has no standing sentence yet. Instructions aren't
        // progress; do not present them as one or invent a summary here.
    }

    private var title: some View {
        Text(verbatim: inALine(project.name)).type(.title2).foregroundStyle(Paint.text)
            .accessibilityAddTraits(.isHeader)
    }

    private var faces: some View {
        HStack(spacing: Space.s) {
            ForEach(project.bots, id: \.self) { bot in
                Opening(place: .bot(bot), spoken: inALine(bot)) {
                    FaceView(look: seen.looks[bot], pixel: Phone.projectFace / CGFloat(Pixels.width), isSquare: false)
                        .frame(width: Space.tap, height: Space.tap)
                        .contentShape(.rect)
                }
            }
        }
    }
}
