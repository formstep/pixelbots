import ForgeDemo
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

@MainActor @Suite(.serialized) struct RoutinesTests {
    @Test func phoneMenuOpensAReadOnlyPage() async throws {
        let demo = try await Demo()
        let at = Whereabouts()
        at.tap(.projects)
        let menu = try await Stage(
            PhoneMenu(session: demo.session, pairAgain: nil, usage: {}, settings: {}),
            of: demo.session, .dark, at)
        let button = try #require(try await menu.heard().first { $0.role == "AXMenuButton" })
        let items = try await menu.openMenu(button)
        let index = try #require(items.items.firstIndex { $0.title == "Routines" })
        #expect(items.items[index].image != nil)
        items.performActionForItem(at: index)
        #expect(at.open[.projects] == [.routines])
        #expect(StartsAt("routines")?.places == [.routines])
    }

    @Test(arguments: [Setting.dark, .light, .narrow, .largest])
    func readOnlyOnThePhoneEvenWithALocalDemo(_ setting: Setting) async throws {
        let demo = try await Demo()
        let stage = try await Stage(
            PushedScreen(session: demo.session, place: .routines, tab: .chats),
            of: demo.session, setting, at: .routines)
        let top = try await stage.heard()
        try stage.picture().keep("phone-routines-\(setting.name)")
        try await stage.scroll()
        let heard = top + (try await stage.heard())
        for word in ["Board summary", "lead", "17:45", "tester", "02:00", "an incident opens", "Stopped"] {
            #expect(heard.contains { $0.label.contains(word) }, "\(word)")
        }
        let switches = heard.filter { $0.role == "AXCheckBox" }
        #expect(switches.contains { $0.label == "Nightly e2e" && $0.value == "1" })
        #expect(switches.contains { $0.label == "Heal incident" && $0.value == "0" })
        #expect(switches.allSatisfy { !$0.isOn })
        #expect(!heard.contains { $0.role == "AXTextField" })
    }

    @Test func pairedMacShowsStatusWhilePausedWithoutAnySwitches() async throws {
        let list = """
            {"here":true,"paused_at_ms":1234,"routines":[
              {"name":"board","action":{"kind":"bot","bot":"lead"},"switch":"on"},
              {"name":"check","action":{"kind":"workflow","workflow":"build"},"switch":"off"}]}
            """
        let session = Session(link: StagedLink(answers: [.routineList: list]), clock: .demo())
        let stage = try await Stage(DeskView(session: session, opening: "routines"), of: session,
                                    Setting(name: "mac", screen: CGSize(width: 950, height: 740), foot: 0, head: 0))
        let heard = try await stage.heard()
        for word in ["Paused", "workflow build", "Off"] {
            #expect(heard.contains { $0.label.contains(word) }, "\(word)")
        }
        #expect(!heard.contains { ["AXCheckBox", "AXTextField"].contains($0.role) })
    }
}
