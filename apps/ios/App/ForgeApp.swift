import ForgeDemo
import ForgePhone
import ForgeStore
import ForgeUI
import SwiftUI

/// The entry, and nothing else: it makes the way to a Mac and hands it to
/// the screens. With `-demo` that's the made-up factory, which needs no Mac
/// and reads no key (docs/spec-ios.md §8.3).
@main
struct ForgeApp: App {
    private enum Way {
        case demo(Session)
        case mac(Entry)
    }

    @State private var way = Self.way()

    var body: some Scene {
        WindowGroup {
            Group {
                switch way {
                case .demo(let session): RootView(session: session)
                case .mac(let entry): EntryView(entry: entry)
                }
            }
            .listens()
        }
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
