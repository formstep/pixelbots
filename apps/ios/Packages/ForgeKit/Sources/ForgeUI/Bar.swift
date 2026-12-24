import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// `◆ 4`, top right: what waits for you in this factory. Its place is empty
/// when nothing does.
struct WaitingMark: View {
    let count: Int
    let open: () -> Void

    var body: some View {
        Button(action: open) {
            HStack(spacing: Space.xs) {
                Symbol.asks.image
                    .font(Typeface.headline.scaled(by: Symbol.asks.share))
                Text(verbatim: "\(count)")
                    .font(Typeface.headline)
            }
            .foregroundStyle(Paint.accent)
        }
        .accessibilityLabel(Text(verbatim: waitForYou(count)))
    }
}

/// The factory's name, top left: the factories on this Mac, and Settings
/// (docs/spec-ios.md §5.14).
struct FactoryMenu: View {
    let session: Session
    let openSettings: () -> Void

    var body: some View {
        if let shown = session.shownFactory {
            Menu {
                ForEach(session.factories.value ?? [], id: \.id) { factory in
                    row(factory, isShown: factory.id == shown.id)
                }
                Divider()
                Button(action: openSettings) {
                    Label {
                        Text("Settings")
                    } icon: {
                        Symbol.settings.image
                    }
                }
            } label: {
                name(shown)
            }
            .accessibilityLabel(Text(verbatim: spoken(shown)))
        }
    }

    private func row(_ factory: FactorySummary, isShown: Bool) -> some View {
        let isChosen = Binding(get: { isShown }, set: { _ in session.choose(factory.id) })
        return Toggle(isOn: isChosen) {
            Text(verbatim: inALine(factory.name))
            if let under = Self.under(factory, waiting: session.stores[factory.id]?.waiting ?? 0) {
                Text(verbatim: under)
            }
            if factory.standing?.mark == .warns {
                Symbol.warns.image
            }
        }
    }

    /// What stands under a factory's name: what's wrong with it, or what
    /// waits there.
    static func under(_ factory: FactorySummary, waiting: Int) -> String? {
        factory.standing?.word ?? (waiting > 0 ? waitForYou(waiting) : nil)
    }

    private func name(_ shown: FactorySummary) -> some View {
        HStack(spacing: Space.xs) {
            Text(verbatim: inALine(shown.name))
                .font(Typeface.headline)
                .foregroundStyle(Paint.text)
                .lineLimit(1)
            if session.waitsElsewhere {
                Symbol.asks.image
                    .font(Typeface.headline.scaled(by: Symbol.asks.share))
                    .foregroundStyle(Paint.accent)
            }
            Symbol.menu.image
                .font(Typeface.headline.scaled(by: Symbol.menu.share))
                .foregroundStyle(Paint.muted)
        }
    }

    private func spoken(_ shown: FactorySummary) -> String {
        let name = "Factory \(inALine(shown.name))"
        let elsewhere = session.waitsElsewhere ? ", asks wait in another factory" : ""
        return "\(name)\(elsewhere). Factories and settings"
    }
}

extension FactorySummary {
    fileprivate var standing: Standing? {
        Standing.of(factory: self)
    }
}
