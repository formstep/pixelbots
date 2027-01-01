import Testing
@testable import ForgeText

@Suite struct MessageNamesTests {
    let names = MessageNames(projects: ["shop", "gift cards"], cards: [83: "Refund an item"],
                             bots: ["backend-developer"], files: ["export.md": .file(project: "shop", name: "export.md")])

    func links(_ text: String) -> [MessageNames.Link] {
        let markup = Markup(text)
        return markup.blocks.flatMap { block -> [MessageNames.Link] in
            guard case .line(let line) = block else { return [] }
            return line.pieces.flatMap { names.links(in: markup, piece: $0) }
        }
    }

    @Test func existingNamesHaveInternalDestinations() {
        let found = links("shop, gift cards; #83 and @backend-developer: export.md.")
        #expect(found.map(\.label) == ["shop", "gift cards", "Refund an item", "@backend-developer", "export.md"])
        #expect(found.map(\.destination) == [.project("shop"), .project("gift cards"), .card(83), .bot("backend-developer"), .file(project: "shop", name: "export.md")])
    }

    @Test(arguments: ["`shop #83 @backend-developer export.md`", "```\nshop #83\n```", "https://shop.test/#83", "[shop](https://shop.test/#83)", "83 #84 @missing nowhere.md", "s\u{200b}hop", "shop\u{200b}", "@backend-\u{202e}developer", "#83\u{2060}", "myshop shopify shop.test /shop a@backend-developer"])
    func refusedNames(_ text: String) { #expect(links(text).isEmpty) }

    @Test func hiddenCatalogNamesCannotCreateLinks() {
        let names = MessageNames(projects: ["sh\u{200b}op"])
        let markup = Markup("sh\u{200b}op")
        guard case .line(let line) = markup.blocks.first else { Issue.record("line"); return }
        #expect(line.pieces.flatMap { names.links(in: markup, piece: $0) }.isEmpty)
    }

    @Test func aDestinationURLMustBelongToThisCatalog() {
        let target = MessageDestination.bot("backend-developer")
        #expect(names.destination(for: target.url) == target)
        #expect(names.destination(for: MessageDestination.card(84).url) == nil)
        #expect(names.destination(for: MessageDestination.file(project: "other", name: "export.md").url) == nil)
    }
}

@Test func aLargeBoardFindsOnlyWholeCardAndBotNames() {
    let cards = Dictionary(uniqueKeysWithValues: (1...500).map { ($0, "Work \($0)") })
    let names = MessageNames(projects: ["shop", "shop orders"], cards: cards, bots: ["qa", "qa-two"])
    let text = String(repeating: "Read #499 in shop orders with @qa-two. Skip #501, #49a, #499x and @qa-team. ", count: 40)
    let markup = Markup(text)
    let found = markup.blocks.flatMap { block -> [MessageNames.Link] in
        guard case .line(let line) = block else { return [] }
        return line.pieces.flatMap { names.links(in: markup, piece: $0) }
    }
    #expect(found.map(\.destination) == Array(repeating: [MessageDestination.card(499), .project("shop orders"), .bot("qa-two")], count: 40).flatMap { $0 })
}
