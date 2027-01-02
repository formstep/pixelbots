#if os(macOS)
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// The phones and other Macs that follow this Forge, and how another one is
/// let in.
struct DeskPhones: View {
    let session: Session
    let store: FactoryStore

    @State private var door: PhoneDoor?
    @State private var problem: String?
    @State private var leaving: PhoneStatus.Phone?

    var body: some View {
        let status = store.shelf.phones.value
        VStack(alignment: .leading, spacing: 0) {
            SectionLabel(name: "Phones and other Macs")
            if let problem { FailureLine(words: flowing(problem)) }
            ForEach(status.map { PhoneWords.warnings(of: $0, moment) } ?? [], id: \.self) {
                FailureLine(words: $0)
            }
            SettingsRows {
                ForEach(status?.phones ?? [], id: \.number) { phone in
                    SettingsRow(
                        symbol: .phone, name: "\(inALine(phone.name))",
                        why: "\(PhoneWords.seen(phone, moment))"
                    ) {
                        Button("Remove…") { leaving = phone }
                            .buttonStyle(AnswerStyle(isQuiet: true, hangs: true))
                    }
                }
                SettingsRow(
                    symbol: .add, name: status?.phones.isEmpty == true ? "No paired devices" : "Pair another device",
                    why: "Choose Pair, then compare the six digits on both devices."
                ) {
                    Button("Pair…") { door = store.openDoor() }
                        .buttonStyle(AnswerStyle())
                        .disabled(!store.isConnected || status == nil)
                }
            }
        }
        .confirmationDialog(
            Text(verbatim: "Remove \(inALine(leaving?.name ?? ""))?"), isPresented: isLeaving,
            titleVisibility: .visible, presenting: leaving
        ) { phone in
            Button("Remove", role: .destructive) {
                Task { problem = await store.remove(phone: phone.number) }
            }
            Button("Cancel", role: .cancel) {}
        } message: { _ in
            Text("It's shut out at once. To follow this Pixelbots again, it has to be paired again.")
        }
        .sheet(isPresented: isPairing, onDismiss: { store.retry([.phones]) }) {
            if let door {
                DeskDoor(door: door) { self.door = nil }.onDisappear { door.cancel() }
            }
        }
    }

    private var moment: Moment { session.moment }

    private var isLeaving: Binding<Bool> {
        Binding(get: { leaving != nil }, set: { if !$0 { leaving = nil } })
    }
    private var isPairing: Binding<Bool> {
        Binding(get: { door != nil }, set: { if !$0 { door = nil } })
    }
}

/// From the relay to your yes, one thing at a time.
struct DeskDoor: View {
    let door: PhoneDoor
    let close: () -> Void

    @State private var relay = ""
    @State private var pass = ""
    /// Off for a moment after the digits came, so that no click meant for
    /// what was there before says yes to them.
    @State private var isReady = false

    var body: some View {
        DeskAsking { content } buttons: { buttons }
        .animation(Motion.fade, value: door.stage)
        .task { door.begin() }
        .task(id: door.stage) {
            isReady = false
            try? await Task.sleep(for: Desk.rest)
            isReady = !Task.isCancelled
        }
    }

    @ViewBuilder private var content: some View {
        switch door.stage {
        case .needsRelay:
            AloneTitle("Which relay does it come by?")
            AloneWords("Your Pixelbots Relay carries what's said between the two. It can't read any of it.")
            DeskField(text: $relay, hint: "relay.example.com", isCode: true)
            secret
        case .needsPass(let relay, let why):
            AloneTitle("The relay asks for its pass")
            AloneWords("\(flowing(why)) \(inALine(relay))")
            secret
        case .opening:
            AloneTitle("Opening the way in")
            ProgressView().controlSize(.small).accessibilityHidden(true)
        case .shows(let code):
            AloneTitle("Scan this with Pixelbots on your phone")
            CodePicture(code: code)
            AloneWords("For another Mac, copy the code and paste it there. It's good for two minutes.")
        case .asks(let asks):
            AloneTitle("Does it show the same number?")
            Digits(digits: asks.digits)
            AloneWords("\(inALine(asks.name)) asks to be let in.")
        case .checking:
            AloneTitle("Waiting for it to come back")
            ProgressView().controlSize(.small).accessibilityHidden(true)
        case .paired(let asks):
            AloneSymbol(.done)
            AloneTitle("It's in")
            AloneWords("\(inALine(asks.name)) follows this Pixelbots from now on.")
        case .refused:
            AloneTitle("It wasn't let in")
            AloneWords("If it was yours, try once more.")
        case .failed(let words):
            AloneTitle("That didn't work")
            FailureLine(words: flowing(words))
        }
    }

    private var secret: some View { SecretField(text: $pass, name: "The relay's pass") }

    @ViewBuilder private var buttons: some View {
        switch door.stage {
        case .needsRelay:
            DeskLeave("Cancel", act: close)
            DeskGo("Go on", isOn: !relay.allSatisfy(\.isWhitespace)) {
                open(relay.trimmingCharacters(in: .whitespaces))
            }
        case .needsPass(let relay, _):
            DeskLeave("Cancel", act: close)
            DeskGo("Go on", isOn: !pass.isEmpty) { open(relay) }
        case .shows(let code):
            DeskLeave("Cancel", act: close)
            Button("Copy the code") { Self.copy(code) }.buttonStyle(AnswerStyle())
        case .asks:
            // No key says yes: you look at the other one first.
            Button("No") { door.answer(false) }.buttonStyle(AnswerStyle()).disabled(!isReady)
            Button("Yes, let it in") { door.answer(true) }
                .buttonStyle(AnswerStyle(isFirst: true))
                .disabled(!isReady)
        case .opening, .checking: DeskLeave("Cancel", act: close)
        case .paired: DeskGo("Done", act: close)
        case .refused, .failed:
            DeskLeave("Close", act: close)
            DeskGo("Try again") { door.open() }
        }
    }

    private func open(_ relay: String) {
        door.open(relay: relay, pass: pass)
        pass = ""
    }

    /// Marked as a secret, so that programs that keep what you copy don't.
    private static func copy(_ code: String) {
        let board = NSPasteboard.general
        board.clearContents()
        board.setString(code, forType: .string)
        board.setString("", forType: NSPasteboard.PasteboardType("org.nspasteboard.ConcealedType"))
    }
}

/// The code as a phone's camera reads it: dark on light, in both appearances.
struct CodePicture: View {
    let code: String

    var body: some View {
        if let picture = Self.drawn(code) {
            Image(decorative: picture, scale: 1)
                .interpolation(.none)
                .resizable()
                .scaledToFit()
                .frame(width: Desk.code, height: Desk.code)
                .padding(Desk.codeRoom)
                .background(.white, in: .rect(cornerRadius: Corner.box))
                .accessibilityElement()
                .accessibilityLabel("A code to scan")
                .accessibilityAddTraits(.isImage)
        }
    }

    /// One pixel for each of its squares.
    static func drawn(_ code: String) -> CGImage? {
        let filter = CIFilter(
            name: "CIQRCodeGenerator",
            parameters: ["inputMessage": Data(code.utf8), "inputCorrectionLevel": "M"])
        guard let image = filter?.outputImage else { return nil }
        return CIContext().createCGImage(image, from: image.extent)
    }
}

/// What's said of the paired ones.
enum PhoneWords {
    static func seen(_ phone: PhoneStatus.Phone, _ moment: Moment) -> String {
        if phone.isHere { return "here now" }
        return phone.seenMs.map { "last here \(moment.when($0))" } ?? "hasn't connected yet"
    }

    /// What isn't as it should be. Nothing is said of a connection that's
    /// there.
    static func warnings(of status: PhoneStatus, _ moment: Moment) -> [String] {
        var said: [String] = []
        if status.connection.state == .known(.away) {
            let since = status.connection.sinceMs.map { " since \(moment.when($0))" } ?? ""
            let why = status.connection.why.map { ": " + flowing($0) } ?? "."
            said.append("They can't reach this Mac\(since)\(why)")
        }
        if let at = status.anotherMacMs {
            said.append(
                "Another Mac used this Mac's place at the relay, last \(moment.when(at)). If it isn't yours, remove all of these and pair them again."
            )
        }
        for its in status.failed {
            let name = status.phones.first { $0.number == its.number }.map { inALine($0.name) }
            said.append(
                "Connecting as \(name ?? "phone \(its.number)") failed \(its.times) times in a day. If its network is good, remove it and pair it again."
            )
        }
        for what in status.unfinished {
            switch what.what {
            case .known(.file):
                said.append(
                    "Phone \(what.number ?? 0) is shut out, but Pixelbots can't write that down yet. If Pixelbots restarts before it can, remove it again."
                )
            case .known(.relay):
                said.append("The relay hasn't heard yet that phone \(what.number ?? 0) is removed. It's shut out all the same.")
            case .known(.keys):
                said.append("No phone needs this Mac's keys any more, and they aren't deleted yet. Pixelbots tries again.")
            case .other(let word): said.append("A removal isn't finished: \(inALine(word)).")
            }
        }
        return said
    }
}
#endif
