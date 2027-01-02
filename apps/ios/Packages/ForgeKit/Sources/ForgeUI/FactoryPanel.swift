import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// Native menus place a checkmark on the leading edge, shifting the selected
/// factory. A shared popover gives every name the same leading edge.
struct FactoryPanel<Actions: View, More: View>: View {
    let session: Session
    let close: () -> Void
    @ViewBuilder let actions: Actions
    @ViewBuilder let more: More

    @Environment(\.isDesk) private var isDesk
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        ViewThatFits(in: .vertical) {
            rows.fixedSize(horizontal: false, vertical: true)
            ScrollView { rows }
        }
        .frame(width: isDesk ? Fixed.factoryMenuMac : Fixed.factoryMenuPhone)
        .frame(maxHeight: Fixed.factoryMenuHeight)
        .buttonStyle(FactoryButton())
        .labelStyle(FactoryAction())
        .multilineTextAlignment(.leading)
    }

    private var rows: some View {
        VStack(alignment: .leading, spacing: 0) {
            if let work = session.shownWork {
                WorkMenuItem(work: work, symbol: work.isPaused ? "play.fill" : "pause.fill", close: close)
            }
            actions
            if let factories = session.factories.value, !factories.isEmpty {
                Divider().padding(.vertical, Space.s).padding(.horizontal, Space.s)
                Text("Factories").type(.footnote).fontWeight(.semibold).foregroundStyle(Paint.muted)
                    .accessibilityAddTraits(.isHeader)
                    .padding(.horizontal, Space.m).padding(.bottom, Space.xs)
                ForEach(factories, id: \.id) { factory in
                    choice(factory)
                }
            }
            more
        }
        .padding(Space.s)
    }

    private func choice(_ factory: FactorySummary) -> some View {
        let selected = factory.id == session.shown?.id
        let waiting = session.stores[factory.id]?.waiting ?? 0
        let name = inALine(factory.name)
        let standing = Standing.of(factory: factory)
        let spoken = [name, FactoryMenu.under(factory, waiting: waiting)].compactMap { $0 }.joined(separator: ", ")
        return Button {
            close()
            session.choose(factory.id)
        } label: {
            HStack(spacing: Space.m) {
                if !size.isAccessibilitySize {
                    Image(systemName: standing?.mark == .warns ? "exclamationmark.triangle" : "building.2")
                        .frame(width: Space.xl)
                        .foregroundStyle(standing?.mark == .warns ? Paint.bad : Paint.muted)
                }
                VStack(alignment: .leading, spacing: Space.xs) {
                    Text(verbatim: name).fontWeight(selected ? .semibold : .regular)
                    if let issue = standing {
                        Text(verbatim: String(issue.word.trimmingPrefix("not loaded: ")))
                            .type(.footnote).foregroundStyle(Paint.muted)
                    } else if waiting > 0 {
                        Text("\(waiting) waiting").type(.footnote).foregroundStyle(Paint.muted)
                    }
                }
                .fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 0)
                if selected {
                    Image(systemName: "checkmark").fontWeight(.semibold)
                        .font(.system(size: isDesk ? Desk.icon : Space.xl))
                        .foregroundStyle(Paint.attention)
                }
            }
        }
        .accessibilityLabel(Text(verbatim: spoken))
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}

private struct FactoryAction: LabelStyle {
    @Environment(\.dynamicTypeSize) private var size

    func makeBody(configuration: Configuration) -> some View {
        HStack(spacing: Space.m) {
            if !size.isAccessibilitySize { configuration.icon.frame(width: Space.xl) }
            configuration.title.fixedSize(horizontal: false, vertical: true)
        }
    }
}

private struct FactoryButton: ButtonStyle {
    @Environment(\.isDesk) private var isDesk
    @Environment(\.isEnabled) private var enabled

    func makeBody(configuration: Configuration) -> some View {
        configuration.label.type(.body)
            .foregroundStyle(enabled ? Paint.text : Paint.muted)
            .padding(.vertical, isDesk ? Space.xs : Space.s)
            .padding(.horizontal, Space.m)
            .frame(maxWidth: .infinity, alignment: .leading)
            .frame(minHeight: isDesk ? Space.xxxl : Space.tap)
            .background {
                RoundedRectangle(cornerRadius: Corner.box).fill(Paint.text)
                    .opacity(configuration.isPressed ? Desk.over : 0)
            }
            .clickable(in: RoundedRectangle(cornerRadius: Corner.box))
            .hovered(Corner.box, wider: 0, taller: 0)
    }
}
