#if os(macOS)
import ForgeText
import SwiftUI

extension EnvironmentValues {
    /// Administrative pages are reached from Settings, not the sidebar.
    @Entry var deskDestination = Handed<@MainActor (DeskPlace) -> Void> { _ in }
    @Entry var isDeskSettingsChild = false
    @Entry var deskHeadFace: Look?
    @Entry var deskBackName = ""
}
#endif
