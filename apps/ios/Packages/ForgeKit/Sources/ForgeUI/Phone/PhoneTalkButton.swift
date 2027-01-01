import ForgeStore
import ForgeText
import SwiftUI

struct PhoneTalkButton: View {
    let about: PhoneTalkAbout
    let store: FactoryStore

    @Environment(Whereabouts.self) private var whereabouts
    @Environment(\.measures) private var measures

    var body: some View {
        Button { whereabouts.talk(about: about, in: store) } label: {
            HStack(alignment: .firstTextBaseline, spacing: Space.s) {
                Symbol.phoneChat.drawn(marking: .headline, measures)
                switch about {
                case .bot(let bot): Text("Talk to \(inALine(bot))")
                case .project(let project): Text("Talk about \(inALine(project))")
                case .card: Text("Talk about this")
                }
            }
            .type(.headline)
            .foregroundStyle(Paint.text)
            .frame(maxWidth: .infinity, minHeight: Space.control)
            .background(Paint.panel, in: .capsule)
            .overlay { Capsule().strokeBorder(Paint.fieldEdge, lineWidth: Space.hair) }
            .clipShape(.capsule)
            .contentShape(.capsule)
        }
        .buttonStyle(.plain)
        .overlay(alignment: .top) {
            ReceiptLine(store: store, joined: true)
                .padding(.horizontal, Corner.field)
                .alignmentGuide(.top) { $0[.bottom] }
        }
        .padding(.horizontal, Phone.dockInset)
    }
}
