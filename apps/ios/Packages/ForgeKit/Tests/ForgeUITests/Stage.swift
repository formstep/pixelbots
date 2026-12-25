import AppKit
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

/// How a screen is drawn.
struct Setting {
    var name: String
    var scheme = ColorScheme.dark
    var size = DynamicTypeSize.large
    /// The phone's, as the mockups are drawn: 402 by 874, or 393 by 852.
    var screen = CGSize(width: 402, height: 874)
    /// The screen's safe foot: the home indicator's, none, or the keyboard.
    var foot: CGFloat = 34
    var isSolid = false
    var isStill = false

    static let keyboard: CGFloat = 336

    static let dark = Setting(name: "dark")
    static let light = Setting(name: "light", scheme: .light)
    static let largest = Setting(
        name: "ax3", size: .accessibility3, screen: CGSize(width: 393, height: 852))
    static let all = [dark, light, largest]

    /// How high the prompt is with one line of text.
    var prompt: CGFloat { Fixed.prompt + Measures(size).line - Measures(.large).line }

    func with(_ change: (inout Setting) -> Void) -> Setting {
        var setting = self
        change(&setting)
        return setting
    }
}

/// The system's parts around a screen, which a Mac doesn't have: the status
/// bar's room, the top bar's buttons, and what's at the foot. Only to lay a
/// picture beside the mockups.
private struct Phone<Screen: View>: View {
    let session: Session
    let foot: CGFloat
    @ViewBuilder let screen: Screen

    var body: some View {
        screen
            .safeAreaPadding(.bottom, foot)
            .safeAreaPadding(.top, Stage.bar)
            .overlay(alignment: .top) {
                HStack {
                    if let shown = session.shownFactory {
                        glass {
                            FactoryLabel(
                                name: shown.name, waitsElsewhere: session.waitsElsewhere)
                        }
                    }
                    Spacer()
                    if let count = session.shown?.waiting, count > 0 {
                        glass { WaitingLabel(count: count) }
                    }
                }
                .dynamicTypeSize(.large)
                .padding(.horizontal, Space.l)
                .padding(.top, Stage.statusBar)
                .accessibilityHidden(true)
            }
            .overlay(alignment: .bottom) {
                if foot == Setting.keyboard {
                    Rectangle().fill(Paint.panel).frame(height: foot)
                }
            }
    }

    private func glass(@ViewBuilder _ label: () -> some View) -> some View {
        label()
            .padding(.horizontal, 14)
            .frame(height: Space.tap)
            .background(Paint.raised, in: .capsule)
    }
}

/// As sharp as a picture is kept, whatever screen the Mac has.
private final class SharpWindow: NSWindow {
    override var backingScaleFactor: CGFloat { CGFloat(Drawn.scale) }
    override var canBecomeKey: Bool { true }
}

/// A screen in a window that's never put on the Mac's own screen.
@MainActor
final class Stage {
    static let statusBar: CGFloat = 62
    /// The top bar's lower edge.
    static let bar: CGFloat = 114

    private let window: NSWindow
    private let host: NSView

    init(
        _ screen: some View, of session: Session, _ setting: Setting = .dark,
        _ whereabouts: Whereabouts = Whereabouts()
    ) async throws {
        let page = Phone(session: session, foot: setting.foot) { screen }
            .frame(width: setting.screen.width, height: setting.screen.height)
            .background(Paint.canvas)
            .ignoresSafeArea()
            .monospacedDigit()
            .scrollIndicators(.never)
            .tint(Paint.text)
            .environment(whereabouts)
            .environment(\.colorScheme, setting.scheme)
            .environment(\.dynamicTypeSize, setting.size)
            .environment(\._accessibilityReduceTransparency, setting.isSolid)
            .environment(\._accessibilityReduceMotion, setting.isStill)
        host = NSHostingView(rootView: page)
        host.frame = CGRect(origin: .zero, size: setting.screen)
        window = SharpWindow(
            contentRect: host.frame, styleMask: .borderless, backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.appearance = NSAppearance(named: setting.scheme == .dark ? .darkAqua : .aqua)
        window.contentView = host
        try await settle()
    }

    isolated deinit {
        window.close()
    }

    /// What's measured on the screen is laid out once more, and what fades
    /// is done.
    func settle(for wait: Duration = .milliseconds(300)) async throws {
        host.layoutSubtreeIfNeeded()
        try await Task.sleep(for: wait)
        host.layoutSubtreeIfNeeded()
    }

    private func views<Kind: NSView>(_ kind: Kind.Type, in view: NSView? = nil) -> [Kind] {
        let view = view ?? host
        return ((view as? Kind).map { [$0] } ?? []) + view.subviews.flatMap { views(kind, in: $0) }
    }

    // MARK: What a person does

    /// Scrolls down by so many points, or to the end.
    func scroll(by points: CGFloat = .infinity) async throws {
        // The prompt's text may scroll too: the list is the first.
        let list = try #require(views(NSScrollView.self).first)
        let clip = list.contentView
        let start = clip.bounds.minY
        // Rows are made as they come on screen, and the end moves with them.
        for _ in 0..<6 {
            let high = try #require(list.documentView).frame.height
            let end = high - clip.bounds.height + list.contentInsets.bottom
            clip.scroll(to: CGPoint(x: 0, y: min(start + points, end)))
            list.reflectScrolledClipView(clip)
            try await settle(for: .milliseconds(60))
        }
    }

    /// Taps the prompt.
    func write() async throws {
        window.makeKey()
        let field = try #require(views(NSTextField.self).first { $0.isEditable })
        try #require(window.makeFirstResponder(field))
        try await settle()
    }

    // MARK: What there is to see and hear

    func picture() throws -> Drawn {
        let size = host.bounds.size
        let made = NSBitmapImageRep(
            bitmapDataPlanes: nil, pixelsWide: Int(size.width) * Drawn.scale,
            pixelsHigh: Int(size.height) * Drawn.scale, bitsPerSample: 8, samplesPerPixel: 4,
            hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0,
            bitsPerPixel: 0)
        let bitmap = try #require(made?.retagging(with: .sRGB))
        bitmap.size = size
        host.cacheDisplay(in: host.bounds, to: bitmap)
        return try Drawn(#require(bitmap.cgImage))
    }

    /// One thing VoiceOver stops at.
    struct Heard {
        var role: String
        var label: String
        /// What's written, where something can be.
        var value: String?
        var isSelected: Bool
        /// From the screen's top left.
        var frame: CGRect
    }

    /// What's on the screen, from the top down.
    func heard() async throws -> [Heard] {
        // SwiftUI says nothing until something listens, as VoiceOver does.
        NSApplication.shared.perform(
            NSSelectorFromString("accessibilitySetValue:forAttribute:"), with: true,
            with: "AXEnhancedUserInterface")
        try await settle()
        return heard(in: host).sorted { $0.frame.minY < $1.frame.minY }
    }

    private func heard(in any: Any) -> [Heard] {
        // SwiftUI's own nodes answer the protocol without declaring it.
        let object = any as AnyObject
        guard object.responds(to: #selector(NSAccessibilityProtocol.accessibilityRole)) else {
            return []
        }
        let element = unsafeBitCast(object, to: (any NSAccessibilityProtocol).self)
        let children = element.accessibilityChildren() ?? []
        let role = element.accessibilityRole()?.rawValue ?? ""
        let label = element.accessibilityLabel() ?? element.accessibilityValue() as? String ?? ""
        let below = children.flatMap { heard(in: $0) }
        // A Mac's menu button keeps its label to itself.
        let counts = !label.isEmpty || ["AXTabGroup", "AXMenuButton"].contains(role)
        guard counts else { return below }
        let frame = window.convertFromScreen(element.accessibilityFrame())
        let turned = CGRect(
            x: frame.minX, y: host.bounds.height - frame.maxY, width: frame.width,
            height: frame.height)
        let isSelected = element.isAccessibilitySelected()
        let value = element.accessibilityValue() as? String
        return [
            Heard(role: role, label: label, value: value, isSelected: isSelected, frame: turned)
        ] + below
    }
}
