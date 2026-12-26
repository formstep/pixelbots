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
            /// Twice in a row, so you're asked whether to try again.
            public var again: Bool
        }
    }

    /// The branch a card's work is on.
    public struct Branch: Decodable, Hashable, Sendable {
        public var name: String
        /// The one it goes back to: `main`.
        public var onto: String
        /// None if what it changed can't be read.
        public var files: [File]?
        /// None if it merges nothing, or it can't be told.
        public var comesIn: ComesIn?
        public var byPullRequest: Bool?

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

extension Ask.Branch.Yours: Decodable {
    public init(from decoder: any Decoder) throws {
        let container = try decoder.singleValueContainer()
        if let word = try? container.decode(String.self) {
            self =
                switch word {
                case "along": .along
                case "on_none": .onNone
                default: .other
                }
            return
        }
        // A value's own keys are as they're sent, with or without the
        // decoder's names for them.
        let said = try container.decode([String: String].self)
        if let branch = said["on_branch"] ?? said["onBranch"] {
            self = .onBranch(branch)
        } else {
            self = said["behind"] == nil ? .other : .behind
        }
    }
}
