import ForgeDemo
import ForgePhone
import ForgeStore
import ForgeUI
import SwiftUI

/// The entry, and nothing else: it makes the way to a Mac and hands it to
/// the screens. With `-demo` that's the made-up factory, which needs no Mac
/// and reads no key (docs/spec-ios.md §8.3).
///
/// For a script that takes pictures of it: `-open <place>` is what shows
/// first, `-light` draws it in light whatever the phone is set to, and
/// `-talks` shows the button to talk where the device knows no speech.
@main
struct PixelbotsApp: App {
    private enum Way {
        case demo(Session)
        case mac(Entry)
    }

    @State private var way = Self.way()

    var body: some Scene {
        WindowGroup {
            Group {
                switch way {
                case .demo(let session):
                    RootView(session: session, opening: Self.said(after: "-open"))
                        .preferredColorScheme(
                            CommandLine.arguments.contains("-light") ? .light : nil)
                case .mac(let entry): EntryView(entry: entry)
                }
            }
            .listens(always: CommandLine.arguments.contains("-talks"))
        }
    }

    private static func said(after name: String) -> String? {
        let said = CommandLine.arguments
        guard let at = said.firstIndex(of: name), said.indices.contains(at + 1) else { return nil }
        return said[at + 1]
    }

    private static func way() -> Way {
        if CommandLine.arguments.contains("-demo") {
            return .demo(Session(link: DemoLink(), clock: .demo()))
        }
        let version = Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String
        let keeper = PhoneKeeper(client: "forge-ios/\(version ?? "0")")
        return .mac(Entry(keeper, clock: .phone, lock: AppLock(PhoneOwner())))
    }
}
