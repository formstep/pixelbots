import ForgeText
import ForgeWire
import SwiftUI

struct PhoneResultTried: View {
    let result: ResultInfo
    @Environment(\.measures) private var measures

    var body: some View {
        if result.tainted {
            WarningLine(words: "Written after reading something from outside. Check it before you rely on it.")
        }
        if !result.tried.isEmpty {
            PhoneSection(name: "What was tried")
            VStack(alignment: .leading, spacing: Space.s) {
                ForEach(result.tried.indices, id: \.self) { index in
                    let tried = result.tried[index]
                    HStack(alignment: .firstTextBaseline, spacing: Space.s) {
                        (tried.worked ? Symbol.done : .failed).drawn(beside: .body, measures)
                            .foregroundStyle(tried.worked ? Paint.good : .failed)
                            .accessibilityLabel(Text(tried.worked ? "worked" : "didn't work"))
                        Text(verbatim: flowing(tried.words)).type(.body).foregroundStyle(Paint.text)
                    }
                    .accessibilityElement(children: .combine)
                }
            }
        }
    }
}
