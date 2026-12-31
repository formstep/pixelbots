import ForgeWire

/// What the terminal app says of a bot's memory, in the same words
/// (crates/forge/src/memories.rs): whose it is, what it was learned from and
/// how it went.
extension MemoryWhose {
    /// The heading over the memories of one project, or of all.
    public var heading: String {
        switch self {
        case .everyProject: "Every project"
        case .project(let project): inALine(project)
        case .notKnown: "Project not known"
        }
    }
}

extension MemoryInfo {
    /// `learned on #84: each sed stopped you`. One from before reasons were
    /// kept has only its card, if it had one.
    public func learned(_ leader: Leader) -> String? {
        if why == nil, place?.hasPrefix("#") != true { return nil }
        return because("learned", at: place, why, leader)
    }
}

extension GoneMemory.Gone {
    /// `replaced on #88: the lockfile is pnpm's now`.
    public func said(_ leader: Leader) -> String {
        switch how {
        case .known(.replaced): because("replaced", at: place, why, leader)
        case .known(.dropped): because("dropped", at: place, why, leader)
        case .known(.madeRoom): "dropped to make room"
        case .known(.deleted): "deleted by you"
        case .known(.earlierBot): "from an earlier bot with this name"
        case .other(let word): inALine(word)
        }
    }
}

extension MemoryList {
    /// Those kept, by whose they are: what counts everywhere first, then
    /// each project, then those nobody can place. Within one, as they came.
    public func groups(with words: String = "") -> [(whose: MemoryWhose, memories: [MemoryInfo])] {
        let words = words.split(whereSeparator: \.isWhitespace).map { $0.lowercased() }
        let found = memories.filter { memory in
            let its = ([memory.text, memory.why ?? ""] + memory.tags).joined(separator: " ")
                .lowercased()
            return words.allSatisfy(its.contains)
        }
        return Dictionary(grouping: found, by: \.whose)
            .map { (whose: $0.key, memories: $0.value) }
            .sorted { $0.whose.order < $1.whose.order }
    }
}

extension MemoryWhose {
    fileprivate var order: (Int, String) {
        switch self {
        case .everyProject: (0, "")
        case .project(let project): (1, project)
        case .notKnown: (2, "")
        }
    }
}

/// What happened, where and why, as far as each is known.
private func because(_ what: String, at place: String?, _ why: String?, _ leader: Leader) -> String {
    let there = place.map { "\(what) \(leader.at($0))" } ?? what
    return why.map { "\(there): \(inALine($0))" } ?? there
}
