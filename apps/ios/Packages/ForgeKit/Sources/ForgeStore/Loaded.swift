/// Something read from the Mac: the newest answer, and what went wrong since.
public struct Loaded<Value: Sendable>: Sendable {
    public internal(set) var value: Value?
    /// forged's own words for a read that failed. What was there stays.
    public internal(set) var problem: String?

    init(value: Value? = nil, problem: String? = nil) {
        self.value = value
        self.problem = problem
    }

    /// Whether the first read is over, however it went.
    public var isSettled: Bool {
        value != nil || problem != nil
    }
}
