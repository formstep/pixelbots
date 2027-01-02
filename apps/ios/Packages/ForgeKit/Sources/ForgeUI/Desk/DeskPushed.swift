#if os(macOS)
import ForgeStore
import SwiftUI

/// Mac links resolve to the simpler pages, not the phone's older screens.
struct DeskPushed: View {
    let session: Session
    let store: FactoryStore
    let place: Place

    var body: some View {
        switch place {
        case .card(let number), .asked(let number):
            DeskCardPage(session: session, store: store, number: number)
        case .originalCard(let number):
            OriginalCardPage(session: session, store: store, number: number, tab: .chats)
                .onDesk("", wide: Desk.workPage, saysName: false)
        case .file(let project, let name):
            DeskFiles(session: session, store: store, project: project, opening: name)
        case .document(_, let id):
            DeskDocument(session: session, store: store, id: id, words: "").onDesk("", saysName: false)
        case .projectResults(let name):
            DeskResults(session: session, store: store, project: name)
        case .project(let name), .chat(let name), .next(let name):
            DeskProject(session: session, store: store, name: name)
        case .botDetail(let bot, let detail):
            DeskBotDetails(session: session, store: store, bot: bot, detail: detail)
        case .bot(let bot), .old(let bot):
            DeskBot(session: session, store: store, bot: bot)
        case .conversation(let talk):
            ChatScreen(session: session, store: store, talk: talk).onDesk("Chat")
        case .factorysChat:
            ChatScreen(session: session, store: store, talk: .lead).onDesk(store.lead?.id ?? "Chat")
                .environment(\.deskHeadFace, store.lead.flatMap { store.looks[$0.id] })
        case .activity, .runs:
            DeskBot(session: session, store: store)
        case .run(let number):
            if let card = store.runs.value?.first(where: { $0.number == number })?.card {
                DeskCardPage(session: session, store: store, number: card)
            } else {
                DeskBot(session: session, store: store)
            }
        case .routines, .routine:
            RoutinesScreen(session: session, store: store, tab: .chats).onDesk("Routines")
        case .used:
            UsedScreen(session: session, store: store, tab: .chats).onDesk("Used today")
        case .message(let talk, let id):
            MessageScreen(session: session, store: store, tab: .chats, talk: talk, text: store.longText(id, in: talk))
                .onDesk("Message")
        case .ask, .questions:
            PushedScreen(session: session, place: place, tab: .chats).onDesk("Waiting for you")
        case .quiet:
            Page(
                session, store, .chats, needs: [.projects], problems: [store.projects.problem],
                isRead: store.projects.isSettled
            ) { _ in } content: { _ in
                ForEach(store.quietProjects, id: \.name) { project in
                    Opening(place: .project(project.name), spoken: project.name) {
                        Text(verbatim: project.name).type(.body).foregroundStyle(Paint.text)
                    }
                }
            }
            .onDesk("Quiet projects")
        }
    }
}
#endif
