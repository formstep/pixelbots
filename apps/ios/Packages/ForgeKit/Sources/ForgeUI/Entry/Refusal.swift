import SwiftUI

/// Why something isn't taken, under it (`.under-answers.refused`).
struct Refusal: View {
    let words: String

    @Environment(\.measures) private var measures

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: Space.s) {
            Symbol.failed.drawn(marking: .subheadline, measures)
                .foregroundStyle(Paint.failed)
                .accessibilityHidden(true)
            Text(verbatim: words).foregroundStyle(Paint.text)
        }
        .type(.subheadline)
        .accessibilityElement(children: .combine)
    }
}
