import SwiftUI

/// The pictures of the machine-ux shared pieces (engine off, step progress, the sheet's shape), with their sizes.
/// The renderer lists them as `design.<id>` (one line in CastleUIRender's registry); the CastleDesign tests render and measure them.
public enum SharedPiecesGallery {
    public struct Surface: Identifiable, Sendable {
        public let id: String
        public let width: Double
        public let height: Double
        public let make: @MainActor @Sendable () -> AnyView
    }

    /// The step rows of a create half way: download done, the machine starting.
    public static let runningRows: [StepRow] = [
        StepRow(title: "Linux image ready", status: .done, elapsed: "0:38"),
        StepRow(title: "Starting the machine…", status: .running, elapsed: "0:12"),
        StepRow(title: "Start Docker", status: .waiting),
        StepRow(title: "Set up docker commands", status: .waiting),
    ]

    public static let failedRows: [StepRow] = [
        StepRow(title: "Linux image ready", status: .done, elapsed: "0:38"),
        StepRow(title: "Start the machine", status: .failed, elapsed: "0:04"),
        StepRow(title: "Start Docker", status: .waiting),
        StepRow(title: "Set up docker commands", status: .waiting),
    ]

    @MainActor public static let surfaces: [Surface] = [
        Surface(id: "engine-off.stopped", width: 1040, height: 680) {
            AnyView(EngineOffView(kind: .stopped(machine: "default", otherRunning: "work"), noun: "containers", idPrefix: "design"))
        },
        Surface(id: "engine-off.starting", width: 1040, height: 680) {
            AnyView(EngineOffView(kind: .starting(machine: "default", step: "Starting Docker…", elapsed: "0:12"), noun: "containers", idPrefix: "design"))
        },
        Surface(id: "engine-off.none", width: 1040, height: 680) {
            AnyView(EngineOffView(kind: .noMachine, noun: "containers", idPrefix: "design",
                                  caption: "2 CPUs · 4 GB memory · 100 GB disk · about 300 MB to download, 1 to 5 minutes"))
        },
        Surface(id: "engine-off.no-colima", width: 1040, height: 680) {
            AnyView(EngineOffView(kind: .noColima, noun: "containers", idPrefix: "design"))
        },
        Surface(id: "engine-off.failed", width: 1040, height: 680) {
            AnyView(EngineOffView(kind: .failed(machine: "default", message: "The virtual machine could not start: not enough free disk space"),
                                  noun: "containers", idPrefix: "design"))
        },
        Surface(id: "step-progress.running", width: 470, height: 220) {
            AnyView(StepProgressView(rows: runningRows, line: "starting colima [profile=default]", fraction: nil, total: "step 2 of 4 · 0:50", idPrefix: "design")
                .padding(20).frame(width: 470).modifier(SheetFill()))
        },
        Surface(id: "step-progress.failed", width: 470, height: 220) {
            AnyView(StepProgressView(rows: failedRows, line: "error starting vm: not enough free disk space", fraction: nil, total: "step 2 of 4 · 0:42",
                                     idPrefix: "design")
                .padding(20).frame(width: 470).modifier(SheetFill()))
        },
        Surface(id: "step-progress.download", width: 470, height: 240) {
            AnyView(StepProgressView(rows: [StepRow(title: "Downloading the Linux image (about 300 MB)… 42%", status: .running, elapsed: "0:21"),
                                            StepRow(title: "Start the machine", status: .waiting), StepRow(title: "Start Docker", status: .waiting),
                                            StepRow(title: "Set up docker commands", status: .waiting)],
                                     line: "downloading disk image ...", fraction: 0.42, total: "step 1 of 4 · 0:21", idPrefix: "design")
                .padding(20).frame(width: 470).modifier(SheetFill()))
        },
        Surface(id: "sheet-surface", width: 520, height: 300) { AnyView(SampleSheet()) },
    ]
}

private struct SheetFill: ViewModifier {
    @Environment(\.palette) private var p
    func body(content: Content) -> some View { content.background(p.sheet) }
}

/// A sample sheet over a page: title, message, a card with two rows, ? Cancel Create.
struct SampleSheet: View {
    @Environment(\.palette) private var p
    var body: some View {
        ZStack {
            p.page
            sheet.padding(25)
        }
    }
    private var sheet: some View {
        SheetSurface(title: "New Volume", message: "A volume keeps container data inside the machine default, apart from any container.",
                     help: URL(string: "https://github.com/abiosoft/colima")) {
            FormCard {
                SheetFormRow("Name", divider: false) { Text("my-data").font(.castle(.body)).foregroundStyle(p.text3) }
                SheetFormRow("Driver") { Text("local").font(.castle(.body)).foregroundStyle(p.text2) }
            }
        } footer: {
            Spacer()
            Button("Cancel") {}.buttonStyle(.castle(.secondary)).accessibilityIdentifier("design-sheet-cancel")
            Button("Create") {}.buttonStyle(.castle(.primary)).accessibilityIdentifier("design-sheet-create")
        }
        .accessibilityIdentifier("design-sheet")
    }
}
