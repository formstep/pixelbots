#if os(macOS)
import ForgeStore
import ForgeText
import SwiftUI

enum DeskBotDetail: String, CaseIterable {
    case memory = "Memory"
    case about = "About & permissions"

    var icon: String { self == .memory ? "book" : "person.text.rectangle" }
}

struct DeskBotMenu: View {
    let bot: String
    @Environment(Whereabouts.self) private var whereabouts

    var body: some View {
        Menu {
            Self.actions(for: bot, in: whereabouts)
        } label: {
            Image(systemName: "ellipsis")
                .font(.headline)
                .foregroundStyle(Paint.text)
                .frame(width: Desk.answer, height: Desk.answer)
                .modifier(ControlGlass(shape: Circle()))
                .lighterWhenOver(in: Circle())
        }
        .menuStyle(.button).menuIndicator(.hidden).buttonStyle(.plain)
        .accessibilityLabel(Text(verbatim: "More for \(inALine(bot))"))
        .help("Memory and permissions")
    }

    static func actions(for bot: String, in whereabouts: Whereabouts) -> some View {
        ForEach(DeskBotDetail.allCases, id: \.self) { detail in
            Button(detail.rawValue, systemImage: detail.icon) {
                whereabouts.push(.botDetail(bot, detail))
            }
            .labelStyle(.titleAndIcon)
        }
    }
}

/// Shared by links opened directly and by the menu on a pixelbot's page.
struct DeskBotDetails: View {
    let session: Session
    let store: FactoryStore
    let bot: String
    let detail: DeskBotDetail

    var body: some View {
        if store.isHere {
            Group {
                switch detail {
                case .memory: DeskMemory(session: session, store: store, bot: bot)
                case .about: DeskBotAbout(session: session, store: store, bot: bot)
                }
            }
            .onDesk(detail.rawValue)
            .environment(\.deskParentBot, bot)
        } else {
            DeskBot(session: session, store: store, bot: bot)
        }
    }
}
#endif
