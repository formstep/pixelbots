import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// result.list contains accepted work only. A pending Done ask authorizes
/// result.picture for that card; probe each side, without inventing a result
/// sentence, test, acceptance or replacement for an unavailable side.
struct PhoneAskedResult: View {
    let store: FactoryStore
    let done: Ask.Done
    let run: Int?

    private var subject: PhonePictureSubject {
        PhonePictureSubject(card: done.card,
            pictures: PictureSide.allCases.filter { data($0)?.value != nil },
            bot: done.said?.bot, tainted: done.tainted == true)
    }

    private func data(_ side: PictureSide) -> Loaded<PictureData>? {
        store.shelf[picture: ResultPictureParams(factory: store.id, card: done.card, side: side)]
    }

    var body: some View {
        VStack(alignment: .leading, spacing: Space.l) {
            if !subject.pictures.isEmpty { PhoneResultPair(store: store, subject: subject) }
            ForEach(PictureSide.allCases, id: \.self) { side in
                if let problem = data(side)?.problem {
                    FailureLine(words: "\(side == .before ? "Before" : "After"): \(flowing(problem))") {
                        store.retry([.picture(ofCard: done.card, side)])
                    }
                } else if data(side)?.value == nil {
                    Text(side == .before ? "Reading Before…" : "Reading After…")
                        .type(.footnote).foregroundStyle(Paint.muted)
                }
            }
        }
        .task(id: store.isConnected) {
            for side in PictureSide.allCases { store.want(.picture(ofCard: done.card, side)) }
        }
    }

    @MainActor static func isSettled(_ done: Ask.Done, in store: FactoryStore) -> Bool {
        PictureSide.allCases.allSatisfy { side in
            let data = store.shelf[picture: ResultPictureParams(factory: store.id, card: done.card, side: side)]
            return data.value != nil || data.problem != nil
        }
    }
}
