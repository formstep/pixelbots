import ForgeStore

extension Session {
    /// Asks the Mac for the limits for as long as they're shown: soon again
    /// while it's at its first read or wasn't reached yet, and then seldom.
    func keepLimitsRead() async {
        while !Task.isCancelled {
            await readLimits()
            let isComing = limits.value?.isComing ?? (limits.problem == nil)
            try? await Task.sleep(for: isComing ? .seconds(2) : .seconds(60))
        }
    }
}
