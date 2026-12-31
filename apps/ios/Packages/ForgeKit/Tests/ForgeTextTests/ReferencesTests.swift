import Testing
@testable import ForgeText
@testable import ForgeWire

private let cards = [
    CardInfo(number: 83, column: .known(.backlog), title: "Export button", priority: .known(.normal), updatedAtMs: 0),
    CardInfo(number: 97, column: .known(.backlog), title: "Export prices", priority: .known(.normal), updatedAtMs: 0)
]

@Test func aHashListsProjectsThenNewestCardsAndFiltersBoth() {
    func list(_ text: String) -> Offers? {
        Offers(for: text, bots: [], projects: ["shop", "mobile till"], cards: cards)
    }
    #expect(list("#")?.items == [.reference(.project("shop")), .reference(.project("mobile till")),
        .reference(.card(97)), .reference(.card(83))])
    #expect(list("#expor")?.items == [.reference(.card(97)), .reference(.card(83))])
    #expect(list("#83")?.items == [.reference(.card(83))])
    #expect(list("#export pri")?.items == [.reference(.card(97))])
    #expect(list("#mobile t")?.items == [.reference(.project("mobile till"))])
    #expect(list("#83 ") == nil)
    #expect(list("/new-project for #sho")?.text(taking: .reference(.project("shop"))) == "/new-project for #shop ")
    #expect(list("#SHOP")?.items == [.reference(.project("shop"))])
    #expect(list("About #pri")?.items == [.reference(.card(97))])
    #expect(list("mail#83") == nil)
    #expect(list("#missing") == nil)
    #expect(list("About #8")?.text(taking: .reference(.card(83))) == "About #83 ")
    #expect(list("#sho")?.text(taking: .reference(.project("shop"))) == "#shop ")
    #expect(list("About #till")?.text(taking: .reference(.project("mobile till"))) == "About #mobile till ")
}

@Test func onlyAKnownReferenceAloneOpensInsteadOfSending() {
    let read = { Reference.read($0, projects: ["shop", "mobile till"], cards: cards) }
    #expect(read("#83") == .card(83))
    #expect(read(" #shop \n") == .project("shop"))
    #expect(read("#mobile till") == .project("mobile till"))
    #expect(read("About #83") == nil)
    #expect(read("#83 do it") == nil)
    #expect(read("#999") == nil)
    #expect(read("#unknown") == nil)
}
