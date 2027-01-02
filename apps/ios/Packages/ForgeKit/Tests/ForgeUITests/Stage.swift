import AppKit
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeText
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
    /// The status bar's room.
    var head = Stage.statusBar
    var isSolid = false
    /// With Reduce Motion. The prompt moves all the same.
    var isStill = true
    /// What faces that live do in the picture, where they aren't still.
    var held: [CreatureView.Life: Creature.Moment] = [:]
    /// How long a skeleton waits. A test waits for none.
    var pause = Duration.zero

    static let keyboard: CGFloat = 336

    static let dark = Setting(name: "dark")
    static let light = Setting(name: "light", scheme: .light)
    static let largest = Setting(
        name: "ax3", size: .accessibility3, screen: CGSize(width: 393, height: 852))
    static let all = [dark, light, largest]
    /// The other two the mockups are drawn at: the narrowest phone, which has
    /// no home indicator, and the largest text there is.
    static let narrow = Setting(
        name: "375", screen: CGSize(width: 375, height: 667), foot: 0, head: 20)
    static let ax5 = Setting(name: "ax5", size: .accessibility5)
    static let drawn = all + [narrow, ax5]

    /// How high a phone's prompt is with one line of text: the words, and the
    /// buttons under them. It's 100 at the usual size.
    var prompt: CGFloat { Fixed.prompt + 2 * Fixed.promptWords + Measures(size).line }

    func with(_ change: (inout Setting) -> Void) -> Setting {
        var setting = self
        change(&setting)
        return setting
    }
}

/// The system's parts around an iPhone's screen, which a Mac doesn't have (the
/// Mac app's own window is drawn without them, with no `head`): the status
/// bar's room, the top bar's buttons, and what's at the foot. Only to lay a
/// picture beside the mockups.
private struct Phone<Screen: View>: View {
    let session: Session
    let setting: Setting
    /// What a row opened. None on a tab's first screen.
    let place: Place?
    @ViewBuilder let screen: Screen

    @Environment(Whereabouts.self) private var whereabouts

    var body: some View {
        screen
            .safeAreaPadding(.bottom, setting.foot)
            .safeAreaPadding(.top, setting.head > 0 ? setting.head + Stage.bar - Stage.statusBar : 0)
            .overlay(alignment: .top) {
                HStack {
                    if place != nil {
                        glass { Image(systemName: "chevron.left") }
                    } else if setting.head > 0, whereabouts.tab != .chats || screen is FirstScreen {
                        Text(whereabouts.tab.name).type(.title3).foregroundStyle(Paint.text)
                            .padding(.leading, ForgeUI.Phone.pageInset - Space.l)
                    }
                    Spacer()
                    if place == nil, setting.head > 0 {
                        glass { Image(systemName: "ellipsis") }
                    }
                }
                .overlay {
                    // A chat has the faces of who answers there instead, which
                    // the screen itself gives the system's bar.
                    if let place, !place.hasConversationTitle {
                        BarTitleView(title: phoneBarTitle(place, store: session.shown))
                    }
                }
                .dynamicTypeSize(.large)
                .padding(.horizontal, Space.l)
                .padding(.top, setting.head)
                .padding(.bottom, Space.s)
                .background(Paint.canvas)
                .accessibilityHidden(true)
            }
            .overlay(alignment: .bottom) {
                if setting.foot == Setting.keyboard {
                    Rectangle().fill(Paint.panel).frame(height: setting.foot)
                }
            }
            .environment(\.tabMarks, TabMarks(session.shown))
            // As the app has it: the tabs stand at the foot of a tab's first screen.
            .environment(\.hasTabs, place?.keepsPhoneTabs ?? true)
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
    nonisolated static let statusBar: CGFloat = 62
    /// The top bar's lower edge.
    static let bar: CGFloat = 114

    private let window: NSWindow
    private let host: NSView

    init(
        _ screen: some View, of session: Session, _ setting: Setting = .dark,
        _ whereabouts: Whereabouts = Whereabouts(), at place: Place? = nil,
        ears: Ears? = .hearing()
    ) async throws {
        let page = Phone(session: session, setting: setting, place: place) { screen }
            .frame(width: setting.screen.width, height: setting.screen.height)
            .background(Paint.canvas)
            .ignoresSafeArea()
            .monospacedDigit()
            .scrollIndicators(.never)
            .tint(Paint.text)
            .environment(whereabouts)
            .environment(\.ears, ears)
            .environment(\.colorScheme, setting.scheme)
            .environment(\.dynamicTypeSize, setting.size)
            .environment(\.skeletonPause, setting.pause)
            .environment(\.heldMoments, setting.held)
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

    /// How many pictures in a row are the same once nothing moves, and the
    /// time between two of them. While the prompt moves two are at most.
    private static let atRest = 5
    private static let turn: Duration = .milliseconds(25)

    /// Back once nothing on the screen moves: what's measured was laid out
    /// again, and what fades or springs is done. A time says nothing of that.
    /// All these tests share the main thread, and while another holds it no
    /// frame is drawn: a prompt has been seen to move 1,100 ms after the tap.
    /// So it's turns of that thread that count.
    func settle() async throws {
        var (last, same) = (try shot(scale: 1), 1)
        for _ in 0..<800 where same < Self.atRest {
            try await Task.sleep(for: Self.turn)
            let next = try shot(scale: 1)
            same = next.isSame(as: last) && draftsHaveTheirHeight ? same + 1 : 1
            last = next
        }
        let drafts = drafts.map { "\($0.frame.height) high, wants \(wanted($0))" }
        try #require(same == Self.atRest, "it never came to rest; drafts: \(drafts)")
    }

    /// SwiftUI has been seen to lay out a draft at the height of a field drawn
    /// before it, at another text size, and to set that right only 150 to
    /// 530 ms later. Until then nothing moves, and the field itself already
    /// asks for its own height.
    private var draftsHaveTheirHeight: Bool {
        drafts.allSatisfy { abs($0.frame.height - wanted($0)) < 1 }
    }

    /// The fields with something in them. To an empty one the prompt gives
    /// its height.
    private var drafts: [NSTextField] {
        views(NSTextField.self).filter { $0.isEditable && !$0.stringValue.isEmpty }
    }

    /// Wrapped at its width, and no more lines than it may have.
    private func wanted(_ field: NSTextField) -> CGFloat {
        field.sizeThatFits(CGSize(width: field.frame.width, height: .greatestFiniteMagnitude)).height
    }

    /// How many marks the system moves by itself.
    var movingTiles: Int { views(TilesView.self).count }

    /// Whether a click on one of them stops there, and what's under it isn't
    /// opened.
    var tilesTakeClicks: Bool {
        views(TilesView.self).contains { tiles in
            let middle = tiles.convert(CGPoint(x: tiles.bounds.midX, y: tiles.bounds.midY), to: nil)
            return host.hitTest(host.superview?.convert(middle, from: nil) ?? middle) === tiles
        }
    }

    private func views<Kind: NSView>(_ kind: Kind.Type, in view: NSView? = nil) -> [Kind] {
        let view = view ?? host
        return ((view as? Kind).map { [$0] } ?? []) + view.subviews.flatMap { views(kind, in: $0) }
    }

    // MARK: What a person does

    /// Scrolls down by so many points, or to the end. Says how far it went.
    @discardableResult
    func scroll(
        by points: CGFloat = .infinity, widerThan width: CGFloat = 0,
        narrowerThan most: CGFloat = .infinity, listAt index: Int = 0
    ) async throws -> CGFloat {
        // Choose the sidebar/detail by width; a question's content and
        // answers can then be addressed among the matching scroll views.
        let lists = views(NSScrollView.self).filter { $0.bounds.width > width && $0.bounds.width < most }
        try #require(lists.indices.contains(index))
        let list = lists[index]
        let clip = list.contentView
        let start = clip.bounds.minY
        let end = {
            let high = try #require(list.documentView).frame.height
            let last = high - clip.bounds.height + list.contentInsets.bottom
            // A list that fits has its end on the screen, and stays at its top.
            return max(start, min(start + points, last))
        }
        // Rows are made as they come on screen, and the end moves with them.
        for _ in 0..<12 where try abs(clip.bounds.minY - end()) >= Space.hair {
            clip.scroll(to: CGPoint(x: 0, y: try end()))
            list.reflectScrolledClipView(clip)
            try await settle()
        }
        try #require(try abs(clip.bounds.minY - end()) < Space.hair, "it never came there")
        return clip.bounds.minY - start
    }

    /// Drags the list up by so many points, as a finger does: the list is
    /// told that somebody moves it. Without a finger it's told nothing, as
    /// when VoiceOver moves it. `held` is what comes before the finger is
    /// lifted.
    /// How far the chat is scrolled from its first line.
    func scrolled() throws -> CGFloat {
        let list = try #require(views(NSScrollView.self).first)
        return list.contentView.bounds.minY + list.contentInsets.top
    }

    /// Read-only distance from the document's actual end. Scrolling to
    /// measure this would conceal a failure to follow a growing reply.
    func distanceFromChatEnd() throws -> CGFloat {
        let list = try #require(views(NSScrollView.self).first)
        let high = try #require(list.documentView).frame.height
        let bottom = list.contentView.bounds.maxY - list.contentInsets.bottom
        return max(0, high - bottom)
    }

    func scrollUp(
        by points: CGFloat, byFinger: Bool = true, held: () async throws -> Void = {}
    ) async throws {
        let list = try #require(views(NSScrollView.self).first)
        let clip = list.contentView
        let center = NotificationCenter.default
        if byFinger { center.post(name: NSScrollView.willStartLiveScrollNotification, object: list) }
        let last = max(-list.contentInsets.top, clip.bounds.minY - points)
        clip.scroll(to: CGPoint(x: 0, y: last))
        list.reflectScrolledClipView(clip)
        if byFinger {
            center.post(name: NSScrollView.didLiveScrollNotification, object: list)
            try await held()
            center.post(name: NSScrollView.didEndLiveScrollNotification, object: list)
        }
        try await settle()
    }

    /// Taps the prompt.
    func write() async throws {
        window.makeKey()
        try #require(window.makeFirstResponder(draftField()))
        try await settle()
    }

    /// The Mac-only editor stand-in, for tests of typing and selection.
    func draftField() throws -> NSTextField {
        try #require(views(NSTextField.self).first { $0.isEditable })
    }

    /// The editor in this offscreen window, which need not be the Mac's
    /// global key window. Tests can check its actual insertion point.
    var draftEditor: NSTextView? { window.firstResponder as? NSTextView }

    /// Presses a key of a Mac's keyboard, in this window or in its dialog.
    func press(_ key: UInt16, _ held: NSEvent.ModifierFlags = [], _ characters: String = "", inDialog: Bool = false) throws {
        let its = inDialog ? try #require(dialog) : window
        let event = NSEvent.keyEvent(
            with: .keyDown, location: .zero, modifierFlags: held, timestamp: 0, windowNumber: its.windowNumber,
            context: nil, characters: characters, charactersIgnoringModifiers: characters, isARepeat: false,
            keyCode: key)
        // Offscreen windows aren't the application's key window. Route a
        // command equivalent through its actual window before the global
        // dispatcher, which otherwise silently drops it in a test host.
        if !inDialog, (held.contains(.command) || key == 53), its.performKeyEquivalent(with: try #require(event)) { return }
        // Through the application, where what listens for a key hears it first.
        if !inDialog { its.makeKey() }
        NSApplication.shared.sendEvent(try #require(event))
        // A test's app isn't in front, so no window has the keys: what nobody
        // took is given to the dialog's buttons here.
        if inDialog, dialog != nil { _ = its.performKeyEquivalent(with: try #require(event)) }
    }

    /// The system's dialog over this window.
    var dialog: NSWindow? { window.attachedSheet }

    /// The dialog's buttons, and what it says.
    func dialogParts() throws -> (buttons: [NSButton], words: [String]) {
        let content = try #require(dialog?.contentView)
        return (
            views(NSButton.self, in: content).filter { !$0.title.isEmpty && !$0.isHidden },
            views(NSTextField.self, in: content).map(\.stringValue).filter { !$0.isEmpty })
    }

    /// Closes the keyboard.
    func putAway() throws {
        try #require(window.makeFirstResponder(nil))
    }

    // MARK: What there is to see and hear

    func picture() throws -> Drawn {
        try Drawn(#require(try shot(scale: Drawn.scale).cgImage))
    }

    func dialogPicture() throws -> Drawn {
        let content = try #require(dialog?.contentView)
        // Its glass is the window server's, which draws nothing here.
        let ground = NSColor(Paint.panel.color(window.appearance?.name == .darkAqua ? .dark : .light))
        return try Drawn(#require(try shot(of: content, scale: Drawn.scale, on: ground).cgImage))
    }

    /// The menu a right click at a place on the screen would open.
    func menu(at place: CGPoint) throws -> NSMenu? {
        let point = CGPoint(x: place.x, y: host.bounds.height - place.y)
        let click = NSEvent.mouseEvent(
            with: .rightMouseDown, location: point, modifierFlags: [], timestamp: 0,
            windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)
        let event = try #require(click)
        var view = host.hitTest(host.superview?.convert(point, from: nil) ?? point)
        while let its = view {
            if let menu = its.menu(for: event) { return menu }
            view = its.superview
        }
        return nil
    }

    private func shot(scale: Int) throws -> NSBitmapImageRep { try shot(of: host, scale: scale) }

    private func shot(of host: NSView, scale: Int, on ground: NSColor? = nil) throws -> NSBitmapImageRep {
        host.layoutSubtreeIfNeeded()
        let size = host.bounds.size
        let made = NSBitmapImageRep(
            bitmapDataPlanes: nil, pixelsWide: Int(size.width) * scale,
            pixelsHigh: Int(size.height) * scale, bitsPerSample: 8, samplesPerPixel: 4,
            hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0,
            bitsPerPixel: 0)
        let bitmap = try #require(made?.retagging(with: .sRGB))
        bitmap.size = size
        if let ground, let context = NSGraphicsContext(bitmapImageRep: bitmap) {
            NSGraphicsContext.saveGraphicsState()
            NSGraphicsContext.current = context
            ground.setFill()
            NSRect(origin: .zero, size: size).fill()
            NSGraphicsContext.restoreGraphicsState()
        }
        host.cacheDisplay(in: host.bounds, to: bitmap)
        return bitmap
    }

    /// One thing VoiceOver stops at.
    struct Heard {
        var role: String
        var label: String
        /// What's written, where something can be; 1 or 0 for a switch.
        var value: String?
        /// A heading's, from 1. None where the app says none.
        var level: Int?
        var isSelected: Bool
        /// Whether it takes a tap; VoiceOver says "dimmed" of one that doesn't.
        var isOn: Bool
        /// From the screen's top left.
        var frame: CGRect
        /// The system's adjustable action, as VoiceOver swipes upward.
        var increment: @MainActor () -> Void = {}
        /// Does what a tap on it does.
        var press: @MainActor () -> Void
    }

    /// What's on the screen, from the top down.
    func heard() async throws -> [Heard] {
        try await heardInTurn().sorted { $0.frame.minY < $1.frame.minY }
    }

    /// What's on the screen, in the order of the tree VoiceOver is given.
    func heardInTurn() async throws -> [Heard] {
        // SwiftUI says nothing until something listens, as VoiceOver does.
        NSApplication.shared.perform(
            NSSelectorFromString("accessibilitySetValue:forAttribute:"), with: true,
            with: "AXEnhancedUserInterface")
        try await settle()
        var heard = heard(in: host)
        try await until {
            if heard.isEmpty { heard = self.heard(in: host) }
            return !heard.isEmpty
        }
        return heard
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
        let its = element.accessibilityValue()
        let value = its as? String ?? (its as? NSNumber)?.stringValue
        // The protocol has no name for a heading's level.
        let ask = NSSelectorFromString("accessibilityAttributeValue:")
        let level = object.responds(to: ask)
            ? object.perform(ask, with: "AXHeadingLevel")?.takeUnretainedValue() as? Int : nil
        return [
            Heard(
                role: role, label: label, value: value, level: level, isSelected: isSelected,
                isOn: element.isAccessibilityEnabled(), frame: turned,
                increment: { _ = element.accessibilityPerformIncrement() }
            ) {
                guard role != "AXMenuButton", role != "AXPopUpButton" else {
                    Issue.record("Opening a native menu can capture keyboard input. Use NSHostingMenu offscreen.")
                    return
                }
                _ = element.accessibilityPerformPress()
            }
        ] + below
    }
}

extension NSBitmapImageRep {
    /// Whether two pictures of one size are the same to the last pixel.
    fileprivate func isSame(as other: NSBitmapImageRep) -> Bool {
        guard let a = bitmapData, let b = other.bitmapData else { return false }
        return memcmp(a, b, bytesPerRow * pixelsHigh) == 0
    }
}
