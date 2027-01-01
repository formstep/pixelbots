import ForgeStore
import ForgeWire
import SwiftUI

/// A result is only used on its own work page, never another card's.
struct PhoneFinishedWork: View {
    let store: FactoryStore
    let result: ResultInfo

    var body: some View {
        if PictureSide.allCases.contains(where: result.has) {
            PhoneResultPair(store: store, result: result).padding(.top, Space.s)
        }
        PhoneResultTried(result: result)
        PhoneSection(name: "What was asked")
    }
}
