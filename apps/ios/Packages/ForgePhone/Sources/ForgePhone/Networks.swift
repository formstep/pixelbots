import ForgeLink
import Network

extension PhoneNetwork {
    /// The network this phone is on, now and at each change; nil while it has
    /// none. For one reader.
    static func changes() -> AsyncStream<PhoneNetwork?> {
        AsyncStream { changes in
            let watching = Task {
                for await path in NWPathMonitor() { changes.yield(PhoneNetwork(path)) }
            }
            changes.onTermination = { _ in watching.cancel() }
        }
    }

    /// From one Wi-Fi to another there's a moment without any, so the first
    /// interface is enough to tell two apart.
    private init?(_ path: NWPath) {
        // One that must be asked for first, such as a VPN, comes with a try.
        if path.status == .unsatisfied { return nil }
        self.init(name: path.availableInterfaces.first?.name ?? "")
    }
}
