import ForgeWire

/// A picture may belong to accepted work or a pending Done preview. A
/// preview isn't a ResultInfo: no acceptance, sentence or test is inferred.
struct PhonePictureSubject: Hashable {
    let card: Int
    let pictures: [PictureSide]
    let bot: String?
    let tainted: Bool
    private let revision: ResultInfo?

    init(_ result: ResultInfo) {
        card = result.card
        pictures = PictureSide.allCases.filter(result.has)
        bot = result.bot
        tainted = result.tainted
        revision = result
    }

    init(card: Int, pictures: [PictureSide], bot: String?, tainted: Bool) {
        self.card = card
        self.pictures = pictures
        self.bot = bot
        self.tainted = tainted
        revision = nil
    }

    func has(_ side: PictureSide) -> Bool { pictures.contains(side) }
}
