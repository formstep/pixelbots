import ForgeStore
import ForgeText
import SwiftUI

/// Messages written before project/card conversations were removed. They
/// remain in their original outbox, with their original request identity.
struct PhoneRetainedOutbox: View {
    let store: FactoryStore
    let chat: ChatStore
    let bots: Set<String>

    @State private var readings = Readings()
    @Environment(Whereabouts.self) private var whereabouts

    private var destination: String {
        switch chat.talk {
        case .card(let number): "To card #\(number)"
        case .project(let name): "To project \(inALine(name))"
        default: ""
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: Space.s) {
            Text(verbatim: destination)
                .type(.footnote).foregroundStyle(Paint.muted)
                .accessibilityAddTraits(.isHeader)
            ForEach(chat.outgoing) { message in
                OutgoingView(
                    message: message,
                    reading: readings.of(message.id.uuidString, message.text, most: 12_000),
                    bots: bots, isConnected: store.isConnected, isTooOld: store.isTooOld(message),
                    isRetained: true
                ) {
                    whereabouts.push(.message(chat.talk, message.id.uuidString))
                } send: {
                    Task { _ = await store.sendAgain(message.id, in: chat.talk) }
                } delete: {
                    chat.delete(message.id)
                }
            }
        }
    }
}
