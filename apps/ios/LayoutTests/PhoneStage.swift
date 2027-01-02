import SwiftUI
import XCTest

@testable import ForgeStore
@testable import ForgeUI

/// Hosts the real screen on iOS. Trait changes belong to this controller,
/// never to the Simulator's settings. No connection or system key is used.
@MainActor
final class PhoneStage {
    let whereabouts = Whereabouts()
    private let window: UIWindow
    private let host: UIViewController
    private let previous: UIWindow?

    init(_ session: Session, tab: Tabs, draft: String, scheme: ColorScheme) throws {
        whereabouts.show(try XCTUnwrap(session.shown?.id))
        whereabouts.tap(tab)
        whereabouts.draft = draft
        let scene = try XCTUnwrap(UIApplication.shared.connectedScenes.first as? UIWindowScene)
        previous = scene.keyWindow
        window = UIWindow(windowScene: scene)
        let page = FirstScreen(session: session, tab: tab)
            .background(Paint.canvas)
            .tint(Paint.text)
            .monospacedDigit()
            .environment(whereabouts)
            .environment(\.tabMarks, TabMarks(session.shown))
        host = UIHostingController(rootView: page)
        host.overrideUserInterfaceStyle = scheme == .dark ? .dark : .light
        window.rootViewController = host
        window.makeKeyAndVisible()
    }

    func close() {
        window.endEditing(true)
        window.isHidden = true
        window.rootViewController = nil
        previous?.makeKey()
    }

    var size: DynamicTypeSize = .large {
        didSet {
            host.traitOverrides.preferredContentSizeCategory = switch size {
            case .accessibility3: .accessibilityExtraLarge
            case .accessibility5: .accessibilityExtraExtraExtraLarge
            default: .large
            }
        }
    }

    func field() async throws -> UITextView {
        for _ in 0..<80 {
            if let field = descendants(host.view, UITextView.self).first(where: \.isEditable) {
                return field
            }
            try await Task.sleep(for: .milliseconds(25))
        }
        return try XCTUnwrap(descendants(host.view, UITextView.self).first(where: \.isEditable))
    }

    /// Five consecutive matching layouts, not a delay that can pass at an
    /// old text size. The viewport must have its *current* text's height,
    /// capped by the same two/six-line and available-room rules as the app.
    func settle(
        size: DynamicTypeSize, isWriting: Bool, file: StaticString = #filePath, line: UInt = #line
    ) async throws {
        let field = try await field()
        var same = 0
        var last = "No layout sampled"
        for _ in 0..<120 {
            try await Task.sleep(for: .milliseconds(25))
            host.view.layoutIfNeeded()
            let measures = Measures(size)
            let keyboard = host.view.keyboardLayoutGuide.layoutFrame.minY
            let room = keyboard - host.view.safeAreaInsets.top
            let lines = isWriting
                ? Prompt.lines(in: room, measures, isStacked: size.isAccessibilitySize)
                : (size.isAccessibilitySize ? 2 : 6)
            let whole = field.sizeThatFits(
                CGSize(width: field.bounds.width, height: .greatestFiniteMagnitude)).height
            let wanted = min(whole, CGFloat(lines) * measures.line)
            // Figtree scales a custom font's Large size, not the system
            // font's point size (37/48 rather than 40/53 at AX3/AX5).
            let font = UIFontMetrics(forTextStyle: .body).scaledValue(
                for: Measures(.large).body.size, compatibleWith: host.traitCollection)
            // A hardware keyboard can leave the software keyboard hidden.
            // Focus must survive, and the guide still gives the actual room.
            let fits = abs(field.bounds.height - wanted) < 1
                && field.font?.pointSize == font
                && field.isFirstResponder == isWriting
            same = fits ? same + 1 : 0
            last = "field \(field.bounds.size), wants height \(wanted) (uncapped \(whole)); "
                + "font \(field.font?.pointSize ?? 0), wants \(font); "
                + "focused \(field.isFirstResponder), wants \(isWriting); "
                + "room \(room), keyboard top \(keyboard), lines \(lines); matching samples \(same)/5"
            if same == 5 { return }
        }
        XCTFail("\(size): \(last)", file: file, line: line)
    }

    /// Native view-backed text fields don't appear in ImageRenderer's
    /// pictures. Capture the test window on the Simulator instead.
    func keep(_ name: String, in test: XCTestCase) {
        let image = UIGraphicsImageRenderer(size: window.bounds.size).image { _ in
            window.drawHierarchy(in: window.bounds, afterScreenUpdates: true)
        }
        let attachment = XCTAttachment(image: image)
        attachment.name = name
        attachment.lifetime = .keepAlways
        test.add(attachment)
    }

    private func descendants<Kind: UIView>(_ view: UIView, _ kind: Kind.Type) -> [Kind] {
        ((view as? Kind).map { [$0] } ?? []) + view.subviews.flatMap { descendants($0, kind) }
    }
}
