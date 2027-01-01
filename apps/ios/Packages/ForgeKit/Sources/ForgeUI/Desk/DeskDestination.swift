#if os(macOS)
import ForgeText
import SwiftUI

extension EnvironmentValues {
    /// Open a root page, including when it already has a detail open.
    @Entry var deskDestination = Handed<@MainActor (DeskPlace) -> Void> { _ in }
    @Entry var isDeskSettingsChild = false
    @Entry var deskHeadFace: Look?
    @Entry var deskBackName = ""
}
#endif
