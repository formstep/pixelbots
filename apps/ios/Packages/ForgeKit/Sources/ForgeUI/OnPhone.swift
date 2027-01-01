import ForgeStore
import SwiftUI

// What only iOS has. The package's tests run on a Mac, where none of this
// is compiled: the app's build is its check.

let isPhone: Bool = {
    #if os(iOS)
        true
    #else
        false
    #endif
}()

extension View {
    /// The navigation controls have their own solid ground, just as the
    /// phone's dock does. No scrolled words or faces show through Back.
    func solidPhoneBar() -> some View {
        #if os(iOS)
            toolbarBackground(Paint.canvas, for: .navigationBar)
                .toolbarBackgroundVisibility(.visible, for: .navigationBar)
        #else
            self
        #endif
    }

    /// A bar at an edge of what scrolls. On a phone it's the scroll's own:
    /// what passes under it stays to be seen, softly blurred by the system. A
    /// Mac draws a line along such a bar, so there it only takes its room.
    @ViewBuilder
    func barred(_ edge: VerticalEdge, @ViewBuilder by bar: () -> some View) -> some View {
        if isPhone {
            safeAreaBar(edge: edge, spacing: 0, content: bar)
        } else {
            safeAreaInset(edge: edge, spacing: 0, content: bar)
        }
    }
}

/// Puts words where the person can paste them. Only ever at their own tap on
/// "Copy".
@MainActor
func copy(_ words: String) {
    #if os(iOS)
        UIPasteboard.general.string = words
    #endif
}

/// The app's own page in iOS's Settings.
@MainActor
var settingsPage: URL? {
    #if os(iOS)
        URL(string: UIApplication.openSettingsURLString)
    #else
        nil
    #endif
}

/// Lets `work` go on after the app was left. iOS gives it some seconds, and
/// a Mac, which doesn't stop an app, needs none of this.
@MainActor
func finish(_ work: @escaping @MainActor () async -> Void) {
    #if os(iOS)
        let time = TimeLeft()
        Task {
            await work()
            time.end()
        }
    #endif
}

#if os(iOS)
    /// The time iOS gives an app that was left. It's given back once.
    @MainActor
    private final class TimeLeft {
        private var task = UIBackgroundTaskIdentifier.invalid

        init() {
            task = UIApplication.shared.beginBackgroundTask { [weak self] in self?.end() }
        }

        func end() {
            guard task != .invalid else { return }
            UIApplication.shared.endBackgroundTask(task)
            task = .invalid
        }
    }
#endif

extension View {
    /// The cover over what stands over this view. A Mac's window has none.
    func coversSheets(_ entry: Entry) -> some View {
        #if os(iOS)
            background {
                if entry.lock != nil {
                    CoverWindow(entry: entry, isCovered: entry.isCovered, isLocked: entry.isLocked)
                }
            }
        #else
            self
        #endif
    }

    /// The phone doesn't lock by itself while it `isOn`.
    func keepsAwake(_ isOn: Bool) -> some View {
        #if os(iOS)
            onChange(of: isOn, initial: true) { _, isOn in
                UIApplication.shared.isIdleTimerDisabled = isOn
            }
        #else
            self
        #endif
    }

    /// For what isn't written in a language.
    func takesACode() -> some View {
        #if os(iOS)
            textInputAutocapitalization(.never)
                .keyboardType(.asciiCapable)
                .autocorrectionDisabled()
                .submitLabel(.done)
        #else
            autocorrectionDisabled()
        #endif
    }

    /// A screen over the whole of this one. A Mac, where only tests run, has
    /// none and shows a sheet.
    func covers(
        isPresented: Binding<Bool>, onDismiss: @escaping () -> Void,
        @ViewBuilder content: @escaping () -> some View
    ) -> some View {
        #if os(iOS)
            fullScreenCover(isPresented: isPresented, onDismiss: onDismiss, content: content)
        #else
            sheet(isPresented: isPresented, onDismiss: onDismiss, content: content)
        #endif
    }

    /// What's lifted by a long press, with its corners.
    func lifts(as shape: some Shape) -> some View {
        #if os(iOS)
            contentShape(.contextMenuPreview, shape)
        #else
            self
        #endif
    }

    /// The system's tab bar never shows: the tabs are drawn.
    func hidesSystemTabs() -> some View {
        #if os(iOS)
            toolbarVisibility(.hidden, for: .tabBar)
        #else
            self
        #endif
    }
}
