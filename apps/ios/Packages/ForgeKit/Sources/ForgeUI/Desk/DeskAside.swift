#if os(macOS)
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// A sheet that a command opens.
enum DeskAside: String, Identifiable {
    case putBack, about
    var id: Self { self }
}

/// What git saved before a command threw it away, to bring back.
struct DeskPutBack: View {
    let session: Session
    let store: FactoryStore
    let leave: () -> Void

    @Environment(\.measures) private var measures
    @State private var asked: SnapshotInfo?
    @State private var problem: String?

    var body: some View {
        let saved = store.shelf.snapshots
        DeskSheet(name: "Bring files back") {
            Text("Pixelbots saves your files before a git command throws them away.")
        } rows: {
            if let why = problem ?? saved.problem { FailureLine(words: flowing(why)) }
            if saved.value?.isEmpty == true, saved.problem == nil, problem == nil {
                EmptyLine("No saved copies to restore.")
            }
            ForEach(saved.value ?? [], id: \.id) { snapshot in row(snapshot) }
        } buttons: {
            DeskLeave("Done", act: leave)
        }
        .modifier(KeptUp(store: store, needs: [.snapshots]))
        .confirmationDialog(
            "Bring these files back?", isPresented: Binding(get: { asked != nil }, set: { if !$0 { asked = nil } }),
            titleVisibility: .visible, presenting: asked
        ) { snapshot in
            Button("Bring back") { Task { problem = await store.putBack(snapshot) } }
            Button("Cancel", role: .cancel) {}
        } message: { snapshot in
            Text(verbatim: "\(inALine(snapshot.repo)) goes back to how it was before \(inALine(snapshot.command)). How it is now is saved first.")
        }
    }

    private func row(_ snapshot: SnapshotInfo) -> some View {
        let moment = session.moment
        let place = [snapshot.repo.split(separator: "/").last.map(String.init), snapshot.branch]
            .compactMap(\.self).map(inALine).joined(separator: " · ")
        return DeskSheetRow {
            Text(verbatim: snapshot.held).type(.body).foregroundStyle(Paint.text)
            Text(verbatim: unbroken(snapshot.command)).font(measures.mono(.footnote)).foregroundStyle(Paint.muted)
            Text(verbatim: [place, snapshot.run.map { "run #\($0)" } ?? "you", moment.when(snapshot.createdAtMs)]
                .joined(separator: " · "))
                .type(.footnote).foregroundStyle(Paint.muted)
        } control: {
            if snapshot.restored {
                Text("Brought back").type(.footnote).foregroundStyle(Paint.muted)
            } else {
                Button("Bring back") { asked = snapshot }
                    .buttonStyle(AnswerStyle())
                    .disabled(!store.isConnected)
            }
        }
    }
}

/// Which Forge this is, and what it finds when it looks itself over.
struct DeskAbout: View {
    let session: Session
    let store: FactoryStore
    let leave: () -> Void

    var body: some View {
        let status = store.shelf.status.value
        let checks = store.shelf.checks
        DeskSheet(name: "Pixelbots") {
            if let status {
                let moment = session.moment
                Text(verbatim: "Version \(inALine(status.version)), running since \(moment.when(status.startedAtMs))")
            }
        } rows: {
            if let why = checks.problem { FailureLine(words: flowing(why)) }
            // What's wrong is first.
            ForEach(CheckRows.inOrder(checks.value ?? []), id: \.self) { check in
                DeskSheetRow {
                    Text(verbatim: inALine(check.name)).type(.body).foregroundStyle(Paint.text)
                    Text(verbatim: flowing(check.detail).replacing("`", with: "")).type(.footnote).foregroundStyle(Paint.muted)
                } control: {
                    CheckRows.mark(check)
                }
            }
        } buttons: {
            DeskLeave("Done", act: leave)
        }
        .modifier(KeptUp(store: store, needs: [.status, .checks]))
    }
}

enum CheckRows {
    static func inOrder(_ checks: [Check]) -> [Check] {
        checks.filter { $0.status == .known(.fail) }
            + checks.filter { $0.status != .known(.fail) && $0.status != .known(.ok) }
            + checks.filter { $0.status == .known(.ok) }
    }

    static func mark(_ check: Check) -> some View {
        let (symbol, paint, words): (Symbol, Paint, LocalizedStringKey) =
            switch check.status {
            case .known(.ok): (.done, .muted, "Fine")
            case .known(.fail): (.failed, .bad, "Needs fixing")
            case .known(.warn), .other: (.warns, .text, "Worth a look")
            }
        return symbol.drawn(Desk.icon).foregroundStyle(paint).frame(width: Space.l)
            .accessibilityLabel(Text(words))
            .help(Text(words))
    }
}

/// A sheet with a name, a line under it, rows that scroll, and its buttons.
struct DeskSheet<Under: View, Rows: View, Buttons: View>: View {
    let name: LocalizedStringKey
    @ViewBuilder let under: Under
    @ViewBuilder let rows: Rows
    @ViewBuilder let buttons: Buttons

    var body: some View {
        VStack(alignment: .leading, spacing: Space.l) {
            SheetHead(name: name) { under }
            ScrollView {
                Ruled { rows }
            }
            .scrollIndicators(.never)
            .frame(maxHeight: Desk.picks)
            .fixedSize(horizontal: false, vertical: true)
            SheetFoot { buttons }
        }
        .frame(width: Desk.sheet)
        .padding(Space.xxl)
        .background(Paint.panel)
    }
}

/// What a sheet is, and a line on it.
struct SheetHead<Under: View>: View {
    let name: LocalizedStringKey
    @ViewBuilder let under: Under

    var body: some View {
        VStack(alignment: .leading, spacing: Space.xs) {
            Text(name).type(.title2).foregroundStyle(Paint.text).accessibilityAddTraits(.isHeader)
            under.type(.subheadline).foregroundStyle(Paint.muted)
        }
    }
}

/// A sheet's buttons, at its right.
struct SheetFoot<Buttons: View>: View {
    @ViewBuilder let buttons: Buttons

    var body: some View {
        HStack(spacing: Space.s) { buttons }.frame(maxWidth: .infinity, alignment: .trailing)
    }
}

struct DeskSheetRow<Words: View, Control: View>: View {
    @ViewBuilder let words: Words
    @ViewBuilder let control: Control

    var body: some View {
        HStack(spacing: Space.l) {
            VStack(alignment: .leading, spacing: Space.xs) { words }
                .frame(maxWidth: .infinity, alignment: .leading)
            control
        }
        .padding(.vertical, Space.m)
        .accessibilityElement(children: .contain)
    }
}
#endif
