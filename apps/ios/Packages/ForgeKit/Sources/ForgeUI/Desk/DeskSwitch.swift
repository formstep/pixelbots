#if os(macOS)
import SwiftUI

/// A switch in the accent's color while it's on. The system's own is gray
/// both ways as soon as another window is in front, and then only the knob's
/// side says which it is.
struct DeskSwitchStyle: ToggleStyle {
    @Environment(\.accessibilityReduceMotion) private var isStill

    func makeBody(configuration: Configuration) -> some View {
        HStack(spacing: Space.l) {
            configuration.label
            Button { configuration.isOn.toggle() } label: {
                Capsule(style: .circular)
                    .fill(configuration.isOn ? Paint.accentFill : .raised)
                    .overlay {
                        if !configuration.isOn {
                            Capsule(style: .circular).strokeBorder(Paint.fieldEdge, lineWidth: Space.hair)
                        }
                    }
                    .overlay(alignment: configuration.isOn ? .trailing : .leading) {
                        Circle()
                            .fill(configuration.isOn ? Paint.onAccent : .muted)
                            .padding(Desk.switchRoom)
                    }
                    .frame(width: Desk.switching.width, height: Desk.switching.height)
            }
            .buttonStyle(Held(ink: configuration.isOn ? .onAccent : .text))
            .animation(isStill ? nil : Desk.moves, value: configuration.isOn)
        }
        .accessibilityRepresentation {
            Toggle(isOn: configuration.$isOn) { configuration.label }.toggleStyle(.switch)
        }
    }

    private struct Held: ButtonStyle {
        let ink: Paint

        func makeBody(configuration: Configuration) -> some View {
            configuration.label
                .lighterWhenOver(ink)
                .environment(\.isPressed, configuration.isPressed)
                .contentShape([.interaction, .focusEffect], .capsule)
        }
    }
}

/// It shows what holds on the Mac, and moves at once when you click it.
struct SettingsSwitch: View {
    /// What it's a switch of, which stands beside it.
    let name: LocalizedStringKey
    let isOn: Bool
    let set: (Bool) -> Void

    @State private var shown = false

    init(_ name: LocalizedStringKey, isOn: Bool, set: @escaping (Bool) -> Void) {
        (self.name, self.isOn, self.set) = (name, isOn, set)
    }

    var body: some View {
        Toggle(isOn: Binding(get: { shown }, set: { shown = $0; set($0) })) { EmptyView() }
            .toggleStyle(DeskSwitchStyle())
            .accessibilityLabel(Text(name))
            .onChange(of: isOn, initial: true) { shown = isOn }
    }
}
#endif
