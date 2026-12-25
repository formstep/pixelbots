/// What tells a language's parts apart: LANGUAGES of
/// crates/forge/src/tui/markup/syntax.rs.
struct Language: Sendable {
    /// How a language's other words are told apart.
    enum Words: Hashable, Sendable {
        /// Types start with a capital, and what's called stands before a `(`.
        case code
        /// Keywords in any case, and nothing in a capital's name.
        case query
        /// A key stands before this.
        case keys(String)
        /// A line starts with a command.
        case shell
        /// Each line is one part.
        case diff
    }

    struct Quote: Sendable {
        let mark: String
        var isOverLines = false
    }

    let names: Set<String>
    let keywords: Set<String>
    /// What starts a comment that runs to the line's end.
    let comment: String?
    /// What starts and ends a comment over lines.
    let block: (start: String, end: String)?
    /// What starts and ends a string, those over lines first.
    let quotes: [Quote]
    let words: Words

    private init(
        _ names: String, keywords: String, comment: String?, isStarred: Bool = false,
        overLines: [String] = [], quotes: [String] = ["\"", "'"], _ words: Words
    ) {
        self.names = Self.split(names)
        self.keywords = Self.split(keywords)
        self.comment = comment
        block = isStarred ? ("/*", "*/") : nil
        self.quotes = overLines.map { Quote(mark: $0, isOverLines: true) }
            + quotes.map { Quote(mark: $0) }
        self.words = words
    }

    private static func split(_ words: String) -> Set<String> {
        Set(words.split { $0.isWhitespace }.map { String($0) })
    }

    /// Types in small letters, in one language or another.
    static let builtIn = split(
        """
        bool boolean byte char double f32 f64 float i128 i16 i32 i64 i8 int isize long number str
        string u128 u16 u32 u64 u8 usize void
        """)

    static let all: [Language] = [
        Language(
            "rust rs",
            keywords: """
                as async await break const continue crate dyn else enum extern false fn for if impl
                in let loop match mod move mut pub ref return self Self static struct super trait
                true type unsafe use where while
                """,
            // A `'` starts a lifetime as often as a character.
            comment: "//", isStarred: true, quotes: ["\""], .code),
        Language(
            "js javascript jsx ts typescript tsx mjs",
            keywords: """
                any as async await boolean break case catch class const continue default delete do
                else enum export extends false finally for from function if implements import in
                instanceof interface let new null number of private public readonly return static
                string super switch this throw true try type typeof undefined var void while yield
                """,
            comment: "//", isStarred: true, overLines: ["`"], .code),
        Language(
            "python py",
            keywords: """
                and as assert async await break class continue def del elif else except False
                finally for from global if import in is lambda None nonlocal not or pass raise
                return self True try while with yield
                """,
            comment: "#", overLines: ["\"\"\"", "'''"], .code),
        Language(
            "go golang",
            keywords: """
                bool break byte case chan const continue default defer else error false for func go
                if import int interface map nil package range return select string struct switch
                true type var
                """,
            comment: "//", isStarred: true, overLines: ["`"], .code),
        Language(
            "c h cpp c++ cs csharp java kotlin kt swift php dart scala",
            keywords: """
                abstract bool boolean break case catch char class const continue default do double
                else enum extends false final finally float for fun func guard if implements import
                in int interface let long namespace new nil null nullptr override package private
                protected public return self static string struct super switch template this throw
                true try typedef typename using val var virtual void when while
                """,
            comment: "//", isStarred: true, .code),
        Language(
            "ruby rb elixir ex",
            keywords: """
                and begin case class def do else elsif end ensure false for if in module nil not or
                require rescue return self then true unless until when while yield
                """,
            comment: "#", .code),
        Language(
            "sql sqlite postgres postgresql mysql",
            keywords: """
                add all alter and as asc begin between by case column commit constraint create
                default delete desc distinct drop else end exists foreign from group having if in
                index inner insert into is join key left like limit not null on or order outer
                primary references returning right rollback select set table then union unique
                update values when where with
                """,
            comment: "--", isStarred: true, .query),
        Language(
            "sh bash zsh shell console shellsession fish",
            keywords: """
                case do done elif else esac export fi for function if in local return set then
                until while
                """,
            comment: "#", .shell),
        Language(
            "toml ini env dotenv conf", keywords: "true false", comment: "#",
            overLines: ["\"\"\"", "'''"], .keys("=")),
        Language(
            "json jsonc json5", keywords: "true false null", comment: "//", isStarred: true,
            .keys(":")),
        Language(
            "yaml yml", keywords: "true false null yes no on off", comment: "#", .keys(":")),
        Language("diff patch", keywords: "", comment: nil, quotes: [], .diff),
    ]
}
