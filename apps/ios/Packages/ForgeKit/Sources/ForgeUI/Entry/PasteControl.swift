import SwiftUI

#if os(iOS)
    import UIKit

    /// Apple's Paste button, for which iOS asks nothing. UIKit's, as
    /// SwiftUI's can be made neither as wide as the button under it nor
    /// `raised` with `text` on it.
    struct PasteControl: UIViewRepresentable {
        let paste: (String) -> Void

        func makeCoordinator() -> Target { Target(paste) }

        func makeUIView(context: Context) -> UIPasteControl {
            let look = UIPasteControl.Configuration()
            look.baseBackgroundColor = Self.color(.raised)
            look.baseForegroundColor = Self.color(.text)
            look.cornerStyle = .capsule
            look.displayMode = .iconAndLabel
            let control = UIPasteControl(configuration: look)
            control.target = context.coordinator
            return control
        }

        func updateUIView(_ control: UIPasteControl, context: Context) {
            context.coordinator.paste = paste
        }

        func sizeThatFits(
            _ proposal: ProposedViewSize, uiView: UIPasteControl, context: Context
        ) -> CGSize? {
            let width = proposal.width ?? uiView.intrinsicContentSize.width
            return CGSize(width: width, height: Space.control)
        }

        /// The button keeps the look it was made with, so its colors follow
        /// the phone's appearance themselves.
        private static func color(_ paint: Paint) -> UIColor {
            UIColor { traits in
                UIColor(paint.color(traits.userInterfaceStyle == .dark ? .dark : .light))
            }
        }

        final class Target: UIResponder {
            var paste: (String) -> Void

            init(_ paste: @escaping (String) -> Void) {
                self.paste = paste
                super.init()
                pasteConfiguration = UIPasteConfiguration(forAccepting: NSString.self)
            }

            override func paste(itemProviders: [NSItemProvider]) {
                let text = itemProviders.first { $0.canLoadObject(ofClass: NSString.self) }
                _ = text?.loadObject(ofClass: NSString.self) { [weak self] text, _ in
                    guard let text = text as? String else { return }
                    Task { @MainActor in self?.paste(text) }
                }
            }
        }
    }
#else
    /// Stands in its place in the pictures drawn on a Mac, whose clipboard no
    /// test reads.
    struct PasteControl: View {
        let paste: (String) -> Void

        var body: some View { WideButton("Paste") {} }
    }
#endif
