#if os(macOS)
import ForgeWire

/// Before protocol 50, local project pages also carried pending previews.
/// Done must never present those as accepted work, even from an older Mac.
struct DeskAcceptedResults {
    let results: [ResultInfo]
    let total: Int

    init(_ page: ResultPage, cards: [CardInfo]) {
        let done = Set(cards.filter { $0.isDone && !$0.waitsForYou }.map(\.number))
        results = page.results.filter { done.contains($0.card) }
        // Protocol 50's server counts accepted work before paging. This also
        // removes any previews present in an older server's loaded page.
        total = max(0, page.total - (page.results.count - results.count))
    }
}
#endif
