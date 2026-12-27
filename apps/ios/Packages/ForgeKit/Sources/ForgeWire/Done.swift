extension Ask {
    /// A card whose work ended by itself, and all that a yes does, as
    /// crates/forge-proto/src/approvals/done.rs has it.
    public struct Done: Decodable, Hashable, Sendable {
        /// Its number.
        public var card: Int
        public var title: String
        /// The workflow it has gone through. None if a run of its bot ended.
        public var workflow: String?
        /// What the bot that worked last on it said last.
        public var said: Said?
        /// Whether its work had read content from outside.
        public var tainted: Bool?
        /// The files its work changed, where it's on no branch.
        public var edited: [Edited]?
        public var branch: Branch?
        /// The work that a yes starts at once.
        public var starts: [Start]
        /// The cards that waited only for this one and don't start.
        public var stays: [Stays]?
        public var setsOff: [SetsOff]?
        /// The bot that works on with your words. None if nobody would.
        public var worksOn: String?
        /// When you said yes, if its branch has other work since.
        public var agreedAtMs: Int?
        /// What had changed when you answered, so that you're asked again.
        public var changed: Word<Changed>?
        /// Why its work didn't come in on your last yes.
        public var missed: Missed?

        public struct Said: Decodable, Hashable, Sendable {
            public var bot: String
            public var text: String
        }

        public struct Edited: Decodable, Hashable, Sendable {
            public var path: String
            /// None if they aren't known, as a picture's.
            public var lines: Lines?
            public var deleted: Bool?

            public struct Lines: Decodable, Hashable, Sendable {
                public var added: Int
                public var removed: Int
            }
        }

        public struct Stays: Decodable, Hashable, Sendable {
            public var card: Int
            /// In Forge's words: `it has no bot`.
            public var why: String
        }

        public enum Changed: String, Sendable, CaseIterable {
            case card, commit, starts
        }

        public struct Missed: Decodable, Hashable, Sendable {
            public var onto: String
            public var why: Why
            public var atMs: Int
            /// Twice in a row, so you're asked whether to try again.
            public var again: Bool?
        }

        /// As crates/forge-proto/src/arrivals.rs has it (`NotInWhy`).
        public enum Why: Hashable, Sendable {
            /// These files don't go together with the branch's.
            case conflicts([String])
            case check(Check)
            /// Files of yours that weren't committed were in the way.
            case inTheWay
            case gone
            case unlinked
            case trouble(Trouble)
            /// One this app doesn't know.
            case other
        }

        /// A check that didn't pass.
        public struct Check: Decodable, Hashable, Sendable {
            public var command: String
            /// The time it had, if it ran out of that.
            public var ranOutMs: Int?
            /// The end of what it printed.
            public var printed: String
        }

        public struct Trouble: Decodable, Hashable, Sendable {
            /// In Forge's words: `Git refused to merge it`.
            public var said: String
            public var toDo: String?
            /// A program's words, never Forge's.
            public var printed: String?
            /// Your branch has moved, and Forge couldn't move it back.
            public var moved: Bool?
        }
    }

    /// The branch a card's work is on.
    public struct Branch: Decodable, Hashable, Sendable {
        public var name: String
        /// The one it goes back to: `main`.
        public var onto: String
        /// How much it changed, if that's known.
        public var changed: Changed?
        /// None if what it changed can't be read.
        public var files: [File]?
        /// Those that are other than when you last said yes.
        public var new: [Done.Edited]?
        /// None if it merges nothing, or it can't be told.
        public var comesIn: ComesIn?
        public var byPullRequest: Bool?

        public struct Changed: Decodable, Hashable, Sendable {
            public var files: Int
        }

        public struct File: Decodable, Hashable, Sendable {
            public var file: Done.Edited
            /// Whether the branch it goes back to changed it too.
            public var both: Bool?
        }

        public struct ComesIn: Decodable, Hashable, Sendable {
            /// The commands that have to pass first. None: it's not tested.
            public var checks: [String]?
            /// The last card that comes in there before it.
            public var after: Int?
            /// How many commits the branch has that the card's hasn't.
            public var ahead: Int?
            /// Your checkout, and what becomes of its files.
            public var folder: String
            public var yours: Yours
            /// Your files that aren't committed and are in the way.
            public var inTheWay: [String]?
            public var gone: Bool?
            public var unlinked: Bool?
        }

        public enum Yours: Hashable, Sendable {
            /// They change with it.
            case along
            /// They stay, as the folder is on this other branch.
            case onBranch(String)
            case onNone
            case behind
            case other
        }
    }
}

// What they don't know is `other`, so that the rest of the ask still shows:
// `Known` says that there's more.

extension Ask.Branch.Yours: Decodable {
    private enum Keys: String, CodingKey {
        case onBranch, behind
    }

    public init(from decoder: any Decoder) throws {
        if let word = try? decoder.singleValueContainer().decode(String.self) {
            self =
                switch word {
                case "along": .along
                case "on_none": .onNone
                default: .other
                }
            return
        }
        let container = try decoder.container(keyedBy: Keys.self)
        if let branch = try container.decodeIfPresent(String.self, forKey: .onBranch) {
            self = .onBranch(branch)
        } else {
            self = container.contains(.behind) ? .behind : .other
        }
    }
}

extension Ask.Done.Why: Decodable {
    private enum Keys: String, CodingKey {
        case conflicts, check, inTheWay, other
    }

    private struct Files: Decodable {
        var files: [String]
    }

    public init(from decoder: any Decoder) throws {
        if let word = try? decoder.singleValueContainer().decode(String.self) {
            self =
                switch word {
                case "gone": .gone
                case "unlinked": .unlinked
                default: .other
                }
            return
        }
        let container = try decoder.container(keyedBy: Keys.self)
        if let conflicts = try container.decodeIfPresent(Files.self, forKey: .conflicts) {
            self = .conflicts(conflicts.files)
        } else if let check = try container.decodeIfPresent(Ask.Done.Check.self, forKey: .check) {
            self = .check(check)
        } else if let trouble = try container.decodeIfPresent(Ask.Done.Trouble.self, forKey: .other) {
            self = .trouble(trouble)
        } else {
            self = container.contains(.inTheWay) ? .inTheWay : .other
        }
    }
}
