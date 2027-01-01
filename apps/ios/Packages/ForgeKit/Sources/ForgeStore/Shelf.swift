import ForgeWire

/// What there is to read in a factory beside its chats and cards: the
/// documents, each project's files, what each bot remembers, and what their
/// work came to. Only the Mac
/// app asks for it.
public struct Shelf {
    /// As forged lists them.
    public internal(set) var documents = Loaded<[DocumentInfo]>()
    public internal(set) var settings = Loaded<MacSettings>()
    public internal(set) var atOnce = Loaded<AtOnce>()
    public internal(set) var phones = Loaded<PhoneStatus>()
    public internal(set) var secrets = Loaded<[SecretInfo]>()
    public internal(set) var servers = Loaded<[ServerInfo]>()
    /// The newest first.
    public internal(set) var snapshots = Loaded<[SnapshotInfo]>()
    public internal(set) var workflows = Loaded<[WorkflowInfo]>()
    public internal(set) var checks = Loaded<[Check]>()
    public internal(set) var status = Loaded<DaemonStatus>()
    /// The last shown first.
    public internal(set) var results = Loaded<[ResultInfo]>() {
        // A picture no result has any more is of one that was replaced, or
        // that's gone.
        didSet {
            guard let shown = results.value else { return }
            let all = shown + pages.values.flatMap { $0.value?.results ?? [] }
            let having = Dictionary(all.map { ($0.card, $0) }) { first, _ in first }
            pictures = pictures.filter {
                $0.value.value == nil || having[$0.key.card]?.has($0.key.side) == true
            }
        }
    }
    private struct Page: Hashable {
        let project: String
        let before: ResultCursor?
    }
    private var pages: [Page: Loaded<ResultPage>] = [:]

    public internal(set) subscript(results project: String, before cursor: ResultCursor?) -> Loaded<ResultPage> {
        get { pages[Page(project: project, before: cursor)] ?? Loaded() }
        set { pages[Page(project: project, before: cursor)] = newValue }
    }

    /// A work opened from All may be older than the factory's newest window.
    /// Prefer the latest replacement if already-loaded pages overlap it.
    public func result(ofCard card: Int) -> ResultInfo? {
        ((results.value ?? []) + pages.values.flatMap { $0.value?.results ?? [] })
            .filter { $0.card == card }
            .max { ($0.atMs, $0.run) < ($1.atMs, $1.run) }
    }

    private var pictures: [ResultPictureParams: Loaded<PictureData>] = [:]
    private var texts: [Int: Loaded<DocumentDetail>] = [:]
    private var lists: [String: Loaded<[FileInfo]>] = [:]
    private var files: [FileParams: Loaded<FileDetail>] = [:]
    private var kept: [String: Loaded<MemoryList>] = [:]
    private var bots: [String: Loaded<BotAbout>] = [:]

    /// Lets go of what a project that's gone had.
    mutating func forget(project: String) {
        lists[project] = nil
        pages = pages.filter { $0.key.project != project }
        files = files.filter { $0.key.project != project }
        results.value?.removeAll { $0.project == project }
    }

    public internal(set) subscript(document id: Int) -> Loaded<DocumentDetail> {
        get { texts[id] ?? Loaded() }
        set { texts[id] = newValue }
    }

    public internal(set) subscript(picture one: ResultPictureParams) -> Loaded<PictureData> {
        get { pictures[one] ?? Loaded() }
        set { pictures[one] = newValue }
    }

    /// The last written first.
    public internal(set) subscript(files project: String) -> Loaded<[FileInfo]> {
        get { lists[project] ?? Loaded() }
        set { lists[project] = newValue }
    }

    public internal(set) subscript(file file: FileParams) -> Loaded<FileDetail> {
        get { files[file] ?? Loaded() }
        set { files[file] = newValue }
    }

    /// The last written first.
    public internal(set) subscript(memories bot: String) -> Loaded<MemoryList> {
        get { kept[bot] ?? Loaded() }
        set { kept[bot] = newValue }
    }

    public internal(set) subscript(about bot: String) -> Loaded<BotAbout> {
        get { bots[bot] ?? Loaded() }
        set { bots[bot] = newValue }
    }
}
