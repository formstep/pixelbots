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
            Text("Forge saves your files before a git command throws them away.")
                .type(.subheadline).foregroundStyle(Paint.muted)
        } rows: {
            if let why = problem ?? saved.problem { FailureLine(words: flowing(why)) }
            if saved.value?.isEmpty == true { EmptyLine("Nothing was thrown away yet.") }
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
        let moment = Moment(session.clock.now(), calendar: session.clock.calendar)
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
        DeskSheet(name: "Forge") {
            if let status {
                let moment = Moment(session.clock.now(), calendar: session.clock.calendar)
                Text(verbatim: "Version \(inALine(status.version)), running since \(moment.when(status.startedAtMs))")
                    .type(.subheadline).foregroundStyle(Paint.muted)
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
        let (symbol, paint, words): (String, Paint, LocalizedStringKey) =
            switch check.status {
            case .known(.ok): ("checkmark", .muted, "Fine")
            case .known(.fail): ("xmark", .bad, "Needs fixing")
            case .known(.warn), .other: ("exclamationmark", .text, "Worth a look")
            }
        return Image(systemName: symbol).foregroundStyle(paint).accessibilityLabel(Text(words))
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
            VStack(alignment: .leading, spacing: Space.xs) {
                Text(name).type(.title2).foregroundStyle(Paint.text).accessibilityAddTraits(.isHeader)
                under
            }
            ScrollView {
                VStack(alignment: .leading, spacing: 0) { rows }
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
            .scrollIndicators(.never)
            .frame(maxHeight: Desk.picks)
            .fixedSize(horizontal: false, vertical: true)
            HStack(spacing: Space.s) { buttons }.frame(maxWidth: .infinity, alignment: .trailing)
        }
        .frame(width: Desk.page)
        .padding(Space.xxl)
        .background(Paint.panel)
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
        .overlay(alignment: .bottom) { Rectangle().fill(Paint.raised).frame(height: Space.hair) }
        .accessibilityElement(children: .contain)
    }
}
#endif
