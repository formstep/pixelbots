// The marks in a line's words, as crates/forge-text/src/markup/inline.rs
// reads them: code first, then tags and comments, then links, then bold,
// italic and struck words. Each is looked for once from the line's start, so
// a long line of marks that never close takes no longer to read than any
// other.

/// Whether a line is all there.
enum End {
    case ended
    /// Its bot is still writing it: a mark that's open may still close.
    case open
}

/// What words are of. Only a table's cell has `<br>`, and only a line can
/// say where a link points.
enum Scope {
    case line, cell
}

/// A mark in a line that may mean something.
struct Token: Equatable {
    enum Kind {
        case stars, underscores, tildes
        case bracket, bracketEnd, parenthesis, parenthesisEnd
        /// A backslash before a mark it keeps as written.
        case escape
        /// Where a bare address may start.
        case address
        /// A `<br>` in a cell.
        case lineBreak

        init?(_ byte: UInt8) {
            switch byte {
            case UInt8(ascii: "*"): self = .stars
            case UInt8(ascii: "_"): self = .underscores
            case UInt8(ascii: "~"): self = .tildes
            case UInt8(ascii: "["): self = .bracket
            case UInt8(ascii: "]"): self = .bracketEnd
            case UInt8(ascii: "("): self = .parenthesis
            case UInt8(ascii: ")"): self = .parenthesisEnd
            default: return nil
            }
        }

        /// Whether as many as stand there are one mark.
        var isRun: Bool { self == .stars || self == .underscores || self == .tildes }
    }

    let at: Int
    let length: Int
    let kind: Kind
    /// Whether something may open here: at the line's start or after a
    /// space, an opening mark or other marks that may open.
    let isClear: Bool
    /// Where the last space before underscores ends: they need one inside.
    var space = 0

    var range: Range<Int> { at..<at + length }
    var end: Int { at + length }
}

private enum Emphasis {
    case italic, bold, boldItalic, struck

    init?(_ token: Token) {
        switch (token.kind, token.length) {
        case (.stars, 1), (.underscores, 1): self = .italic
        case (.stars, 2), (.underscores, 2): self = .bold
        case (.stars, 3): self = .boldItalic
        case (.tildes, 2): self = .struck
        default: return nil
        }
    }

    /// Whether words that are `other` are this, or part of it, already.
    func overlaps(_ other: Emphasis) -> Bool {
        switch (self, other) {
        case (.boldItalic, .bold), (.boldItalic, .italic), (.bold, .boldItalic),
            (.italic, .boldItalic):
            true
        default: self == other
        }
    }
}

/// The backticks of code in a line: how many stand on a side, and whether
/// they stand after it too.
struct Code {
    let at: Range<Int>
    let ticks: Int
    let isClosed: Bool
}

/// What a stretch of the line is for what's drawn.
private enum Act {
    case code(Code)
    /// Nothing in it is read.
    case written
    /// A footnote's `[^1]`.
    case label
    /// The bracket before a link's words.
    case opens
    /// The `![` before a picture's.
    case picture
    case hidden
    /// What follows a link's words, when they say their address.
    case closes
    /// One blank column, between a link's words and its address.
    case blank
    case address
    /// An address without words of its own.
    case bare
    case lineBreak
    case start(Emphasis)
    case stop(Emphasis)
}

/// Words of one line, to be read for marks.
struct Words {
    let source: Source
    let at: Range<Int>
    /// How they look where nothing in them says otherwise.
    let look: Markup.Look
    let end: End
    let scope: Scope
    /// Where the last `-->` a comment here may end with ends; 0 if there's
    /// none. And the same for a comment these words start with.
    let comments: Int
    let firstComment: Int

    private typealias Stretch = (at: Range<Int>, act: Act)

    /// Adds their pieces to `pieces`. Gives where the last comment that
    /// starts in them ends, which may be lines below; 0 if none does.
    func read(_ pieces: inout [Markup.Piece]) -> Int {
        // In a line that says where `[a]` points, only an address is read.
        let definition = scope == .line ? source.definition(at) : nil
        let codes = definition == nil ? source.codes(at, end) : []
        let (tokens, comments) = tokens(codes)
        var found = definition == nil ? source.links(tokens) : FoundLinks()
        var acts: [Stretch] = codes.map { ($0.at, .code($0)) }
        if let label = source.footnote(at) { acts.append((label, .label)) }
        acts += comments.map { ($0.lowerBound..<min($0.upperBound, at.upperBound), .written) }
        let bare = addresses(tokens, found, from: definition ?? at.lowerBound)
        acts += bare.map { ($0, .bare) }
        found.written += bare
        if definition == nil {
            acts += emphasis(tokens, found)
            acts += tokens.compactMap { token in
                switch token.kind {
                case .escape: (token.at..<token.at + 1, .hidden)
                case .lineBreak: (token.range, .lineBreak)
                default: nil
                }
            }
        }
        for link in found.links {
            let close = link.words.upperBound
            acts.append(
                link.isPicture
                    ? (link.open - 1..<link.open + 1, .picture) : (link.open..<link.open + 1, .opens))
            if link.saysItsAddress(source) {
                acts.append((link.words, .written))
                acts.append((close..<link.address.upperBound, .closes))
            } else {
                acts.append((close..<close + 1, .blank))
                acts.append((link.address, .address))
            }
        }
        // In the order they were found where two start at one place, which
        // Swift's own sort doesn't promise.
        let ordered = acts.enumerated().sorted {
            ($0.element.at.lowerBound, $0.offset) < ($1.element.at.lowerBound, $1.offset)
        }
        draw(ordered.map(\.element), &pieces)
        return definition == nil ? comments.last?.upperBound ?? 0 : 0
    }

    /// The marks outside `codes`, tags and comments, and where the comments
    /// are.
    private func tokens(_ codes: [Code]) -> (tokens: [Token], comments: [Range<Int>]) {
        var tokens: [Token] = []
        var comments: [Range<Int>] = []
        // Where no tag closes, none after it does either.
        var hasTags = true
        var left = codes[...]
        var place = at.lowerBound
        var (searched, space) = (at.lowerBound, at.lowerBound)
        while place < at.upperBound {
            while let code = left.first, code.at.lowerBound <= place {
                // One that starts in a comment isn't code.
                if code.at.lowerBound == place { place = code.at.upperBound }
                left.removeFirst()
            }
            guard place < at.upperBound else { break }
            let byte = source.bytes[place]
            var length = 1
            var kind = Token.Kind(byte)
            if byte == UInt8(ascii: "\\") {
                let next = source.byte(place + 1, before: at.upperBound)
                if let next, "*_~[]<>#\\|`".utf8.contains(next) { (kind, length) = (.escape, 2) }
            } else if byte == UInt8(ascii: "h") {
                if startsAnAddress(place) { kind = .address }
            } else if byte == UInt8(ascii: "<") {
                if scope == .cell, source.starts(place..<at.upperBound, with: "<br>") {
                    (kind, length) = (.lineBreak, 4)
                } else if let end = comment(place) {
                    comments.append(place..<end)
                    length = end - place
                } else if hasTags, namesATag(place) {
                    if let end = tagEnd(place, left) { length = end - place } else { hasTags = false }
                }
            }
            if let kind {
                if kind.isRun {
                    length = source.count(place..<at.upperBound) { $0 == byte }
                }
                if kind == .underscores {
                    space = source.lastSpace(in: searched..<place) ?? space
                    searched = place
                }
                tokens.append(
                    Token(
                        at: place, length: length, kind: kind,
                        isClear: isClear(place, after: tokens.last), space: space))
            }
            place += length
        }
        return (tokens, comments)
    }

    private func isClear(_ place: Int, after last: Token?) -> Bool {
        if let last, last.end == place, Emphasis(last) != nil { return last.isClear }
        guard let before = source.last(at.lowerBound..<place)?.scalar else { return true }
        return before.properties.isWhitespace || "([\"'".unicodeScalars.contains(before)
    }

    /// Whether the `h` at `place` may be a bare address's, and not in a word.
    private func startsAnAddress(_ place: Int) -> Bool {
        guard source.starts(place..<at.upperBound, with: "http") else { return false }
        guard let before = source.last(at.lowerBound..<place)?.scalar else { return true }
        return !before.isWordly && before != "_" && before != "/"
    }

    /// The bare addresses outside what's `found`, after `from`. Each is read
    /// once, also where it has another in it.
    private func addresses(_ tokens: [Token], _ found: FoundLinks, from: Int) -> [Range<Int>] {
        guard tokens.contains(where: { $0.kind == .address }) else { return [] }
        let unread = found.written + found.links.map { $0.open..<$0.address.upperBound }
        var left = unread.sorted { $0.lowerBound < $1.lowerBound }[...]
        var until = from
        var bare: [Range<Int>] = []
        for token in tokens where token.kind == .address {
            while let next = left.first, next.lowerBound <= token.at {
                until = max(until, next.upperBound)
                left.removeFirst()
            }
            guard token.at >= until, let address = source.address(token.at..<at.upperBound) else {
                continue
            }
            until = address.upperBound
            bare.append(address)
        }
        return bare
    }

    /// Where the comment that starts at `place` ends, if one does.
    private func comment(_ place: Int) -> Int? {
        let from = place + 4
        let last = place == at.lowerBound ? firstComment : comments
        // Never looked for where there's none: each search finds its end.
        guard from + 3 <= last, source.starts(place..<last, with: "<!--") else { return nil }
        return source.find("-->", in: from..<last).map { $0 + 3 }
    }

    /// Whether the `<` at `place` stands before a tag's name or an address.
    private func namesATag(_ place: Int) -> Bool {
        guard let next = source.byte(place + 1, before: at.upperBound) else { return false }
        return Ascii.isLetter(next) || "/!?".utf8.contains(next)
    }

    /// Where the tag that starts at `place` ends, if it does: at a `>`
    /// outside `codes`.
    private func tagEnd(_ place: Int, _ codes: ArraySlice<Code>) -> Int? {
        var codes = codes
        var from = place
        while let end = source.find(">", in: from..<at.upperBound) {
            codes = codes.drop { $0.at.upperBound <= end }
            guard let code = codes.first, code.at.contains(end) else { return end + 1 }
            from = code.at.upperBound
        }
        return nil
    }

    // MARK: Bold, italic and struck

    /// What `tokens` make bold, italic and struck, outside what's `found`.
    private func emphasis(_ tokens: [Token], _ found: FoundLinks) -> [Stretch] {
        var acts: [Stretch] = []
        var runs = runs(tokens, found)
        var waiting: Token?
        // It may become more of them, or close: the next one says.
        if end == .open, let last = runs.last?.token, last.kind == .stars, last.end == at.upperBound
        {
            waiting = last
            runs.removeLast()
        }
        var open: [(token: Token, emphasis: Emphasis)] = []
        for (token, leads) in runs {
            guard let emphasis = Emphasis(token) else { continue }
            let closes = closes(token)
            if closes,
                let from = open.firstIndex(where: {
                    $0.emphasis == emphasis && $0.token.kind == token.kind
                })
            {
                // What opened in it and didn't close stays as written.
                let start = open[from].token
                open.removeSubrange(from...)
                // `__init__` is a name: underscores need a space inside.
                if token.kind == .underscores, token.space <= start.end { continue }
                acts.append((start.range, .start(emphasis)))
                acts.append((token.range, .stop(emphasis)))
            } else if closes, emphasis == .boldItalic,
                let bold = open.firstIndex(where: { $0.token.kind == .stars && $0.emphasis == .bold }),
                let italic = open.firstIndex(where: {
                    $0.token.kind == .stars && $0.emphasis == .italic
                })
            {
                for each in [open[bold], open[italic]] {
                    acts.append((each.token.range, .start(each.emphasis)))
                }
                open.removeSubrange(min(bold, italic)...)
                acts.append((token.range, .stop(emphasis)))
            } else if token.isClear, leads,
                !open.contains(where: { emphasis.overlaps($0.emphasis) })
            {
                open.append((token, emphasis))
            }
        }
        // Stars that can neither open nor close anything are only stars.
        let isClosable = open.contains { $0.token.kind == .stars }
        if let waiting, Emphasis(waiting) != nil, waiting.isClear || isClosable {
            acts.append((waiting.range, .hidden))
        }
        if end == .open {
            // Underscores may still turn out to be a name's.
            acts += open.filter { $0.token.kind != .underscores }
                .map { ($0.token.range, .start($0.emphasis)) }
        }
        return acts
    }

    /// The `*`s, `_`s and `~`s among `tokens` that are read, each with
    /// whether words that may be emphasized follow it.
    private func runs(_ tokens: [Token], _ found: FoundLinks) -> [(token: Token, leads: Bool)] {
        var unread = found.written
        for link in found.links {
            unread.append(link.address)
            if link.saysItsAddress(source) { unread.append(link.words) }
        }
        unread.sort { $0.lowerBound < $1.lowerBound }
        var left = unread[...]
        var until = 0
        var runs: [(token: Token, leads: Bool)] = []
        for token in tokens {
            while let next = left.first, next.lowerBound <= token.at {
                until = max(until, next.upperBound)
                left.removeFirst()
            }
            if token.at >= until, token.kind.isRun { runs.append((token, false)) }
        }
        let opens = Set(found.links.map(\.open))
        var after: (at: Int, leads: Bool)?
        for place in runs.indices.reversed() {
            let token = runs[place].token
            var leads = false
            if Emphasis(token) != nil {
                if let after, after.at == token.end {
                    leads = after.leads
                } else if let next = source.first(token.end..<at.upperBound)?.scalar {
                    // `**/*.rs` and `*.rs` are paths.
                    leads = !next.properties.isWhitespace
                        && !"*_~/\\.".unicodeScalars.contains(next) || opens.contains(token.end)
                }
            }
            runs[place].leads = leads
            after = (token.at, leads)
        }
        return runs
    }

    /// Whether `token` may end emphasis: after a word, and before a space,
    /// punctuation or the line's end.
    private func closes(_ token: Token) -> Bool {
        guard let before = source.last(at.lowerBound..<token.at)?.scalar,
            !before.properties.isWhitespace
        else { return false }
        // A `*` right before stars is one a backslash keeps as written.
        if token.kind == .stars, before == "*" { return false }
        let next = source.first(token.end..<at.upperBound)?.scalar
        return next.map { !$0.isWordly } ?? true
    }

    // MARK: The pieces

    /// Adds the pieces `acts`, in order, part the words into.
    private func draw(_ acts: [Stretch], _ pieces: inout [Markup.Piece]) {
        var now = look
        var from = at.lowerBound
        let add = { (at: Range<Int>, look: Markup.Look, pieces: inout [Markup.Piece]) in
            if !at.isEmpty { pieces.append(Markup.Piece(at: at, look: look)) }
        }
        // Inside one that came first, it's part of that one.
        for (at, act) in acts where at.lowerBound >= from {
            add(from..<at.lowerBound, now, &pieces)
            from = at.upperBound
            switch act {
            case .code(let code):
                let start = at.lowerBound + code.ticks
                let end = at.upperBound - (code.isClosed ? code.ticks : 0)
                add(at.lowerBound..<start, Markup.Look(voice: .ticks), &pieces)
                add(start..<end, Markup.Look(voice: .code, struck: now.struck), &pieces)
                add(end..<at.upperBound, Markup.Look(voice: .ticks), &pieces)
            case .written: add(at, now, &pieces)
            case .label: add(at, Markup.Look(voice: .mark), &pieces)
            case .opens: now.voice = .link
            case .picture: add(at, Markup.Look(voice: .picture), &pieces)
            case .hidden: break
            case .closes: now.voice = look.voice
            case .blank:
                now.voice = look.voice
                add(at, Markup.Look(voice: .blank), &pieces)
            case .address: add(at, Markup.Look(voice: .address), &pieces)
            case .bare:
                var link = now
                link.voice = .link
                add(at, link, &pieces)
            case .lineBreak: add(at, Markup.Look(voice: .lineBreak), &pieces)
            case .start(let emphasis): turn(emphasis, isOn: true, at, &now, &pieces)
            case .stop(let emphasis): turn(emphasis, isOn: false, at, &now, &pieces)
            }
        }
        add(from..<at.upperBound, now, &pieces)
    }

    private func turn(
        _ emphasis: Emphasis, isOn: Bool, _ at: Range<Int>, _ now: inout Markup.Look,
        _ pieces: inout [Markup.Piece]
    ) {
        if emphasis == .bold || emphasis == .boldItalic { now.bold = isOn || look.bold }
        if emphasis == .italic || emphasis == .boldItalic { now.italic = isOn || look.italic }
        if emphasis == .struck {
            now.struck = isOn
            pieces.append(Markup.Piece(at: at, look: Markup.Look(voice: .mark)))
        }
    }
}

extension Source {
    /// Where the last space in `at` ends.
    fileprivate func lastSpace(in at: Range<Int>) -> Int? {
        var end = at.upperBound
        while let before = last(at.lowerBound..<end) {
            if before.scalar.properties.isWhitespace { return end }
            end -= before.length
        }
        return nil
    }

    /// The code in the line at `at`: from some backticks to the next as
    /// many, and in a line that's still open, from some that don't close to
    /// its end.
    func codes(_ at: Range<Int>, _ end: End) -> [Code] {
        let tick = UInt8(ascii: "`")
        var runs: [Range<Int>] = []
        var from = at.lowerBound
        while let start = bytes[from..<at.upperBound].firstIndex(of: tick) {
            from = start + count(start..<at.upperBound) { $0 == tick }
            runs.append(start..<from)
        }
        // Where the next run as long as each one ends, read from the last,
        // so a line of backticks that never close is read once. After a
        // backslash the first backtick of a run opens nothing.
        var later: [Int: Int] = [:]
        var opens: [(ticks: Int, close: Int?)] = []
        for run in runs.reversed() {
            let slashes = bytes[at.lowerBound..<run.lowerBound].reversed()
                .prefix { $0 == UInt8(ascii: "\\") }.count
            let ticks = run.count - slashes % 2
            opens.append((ticks, later[ticks]))
            later[run.count] = run.upperBound
        }
        var codes: [Code] = []
        for (run, opening) in zip(runs, opens.reversed()) {
            let isInside = codes.last.map { run.lowerBound < $0.at.upperBound } ?? false
            guard !isInside, opening.ticks > 0 else { continue }
            let start = run.upperBound - opening.ticks
            if let close = opening.close {
                codes.append(Code(at: start..<close, ticks: opening.ticks, isClosed: true))
            } else if end == .open {
                codes.append(Code(at: start..<at.upperBound, ticks: opening.ticks, isClosed: false))
                break
            }
        }
        return codes
    }
}
