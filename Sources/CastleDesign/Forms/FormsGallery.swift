import SwiftUI

// Gallery pictures for the form rows, dialogs, screens and windows. Registered in `DesignGallery.surfaces`.

private struct FormsPanel<Content: View>: View {
    let content: Content
    init(@ViewBuilder content: () -> Content) { self.content = content() }
    var body: some View { content.padding(CastleSpace.l).frame(maxWidth: .infinity, alignment: .leading).background { CardBackground() } }
}

struct GalleryFormRows: View {
    @State private var name = "dev"
    @State private var empty = ""
    @State private var bad = "my machine!"
    @State private var cpus = 2
    @State private var memory = 4.0
    @State private var kube = false
    @State private var runtime = 0
    var body: some View {
        VStack(alignment: .leading, spacing: CastleSpace.l) {
            LabelledField("Name", text: $name, placeholder: "default", help: "Letters, digits and dashes", id: "gallery-name")
            LabelledField("Name", text: $empty, placeholder: "default", id: "gallery-name-empty")
            LabelledField("Name", text: $bad, problem: "Use letters, digits and dashes only.", id: "gallery-name-bad")
            FormGroup("Resources") {
                StepperRow("CPUs", value: $cpus, in: 1...8, divider: false, id: "gallery-cpus")
                StepperRow("Disk", value: .constant(8), in: 8...100, step: 4, unit: "GB", help: "At the limit: minus is dimmed", id: "gallery-disk")
                SliderRow("Memory", value: $memory, in: 1...16, help: "Shared with the Mac", id: "gallery-memory") { "\(Int($0)) GB" }
                ToggleRow("Kubernetes", isOn: $kube, help: "Adds about 1 GB", id: "gallery-kube")
                ToggleRow("Rosetta", isOn: .constant(true), id: "gallery-rosetta")
                ChoiceRow("Runtime", options: ["Docker", "Containerd"], selection: $runtime, id: "gallery-runtime")
                PathPickerRow("Mount", path: "/Users/someone/Projects/very-long-client-name/services/api/vendor/shared-libraries/src", id: "gallery-mount") {}
                PathPickerRow("Data", path: "", help: "Nothing chosen yet", id: "gallery-data") {}
            }
            FormGroup("Locked") {
                ToggleRow("Kubernetes", isOn: .constant(false), divider: false, id: "gallery-locked").disabled(true)
                StepperRow("CPUs", value: .constant(2), in: 1...8, id: "gallery-locked-cpus").disabled(true)
            }
            .opacity(0.5)
        }
    }
}

struct GalleryDialogs: View {
    @State private var ticked = true
    var body: some View {
        VStack(alignment: .leading, spacing: CastleSpace.l) {
            ConfirmDialog("Stop machine?", message: "Containers on “default” stop. You can start it again.", confirmTitle: "Stop", id: "gallery-stop", confirm: {}, cancel: {})
            ConfirmDialog("Delete machine “default”?", message: "Its containers, images and volumes are deleted and cannot be brought back.", confirmTitle: "Delete", isDestructive: true, id: "gallery-delete", confirm: {}, cancel: {})
            ConfirmDialog("Delete a machine with a very long name that keeps going?", message: "Everything in it is deleted.", confirmTitle: "Delete", isDestructive: true,
                          checkbox: ConfirmCheckbox("Also delete its disk image", isOn: ticked) { ticked = $0 }, id: "gallery-delete-box", confirm: {}, cancel: {})
        }
    }
}

struct GalleryScreens: View {
    var body: some View {
        VStack(alignment: .leading, spacing: CastleSpace.l) {
            ErrorScreen(title: "Colima is not answering", sentence: "The machine did not respond, so nothing here can change.", details: nil, id: "gallery-error").frame(height: 300).background { CardBackground() }
            ErrorScreen(title: "Colima is not answering", sentence: "The machine did not respond, so nothing here can change.", details: "FATA[0000] error starting vm: exit status 1\nlimactl: instance \"colima\" is not running", showsDetails: true, id: "gallery-error-details").frame(height: 380).background { CardBackground() }
            ErrorScreen(title: "Something went wrong while talking to the machine named after a very long project folder", sentence: String(repeating: "A very long sentence about the cause that keeps wrapping. ", count: 4), actionTitle: "Try Again", id: "gallery-error-long").frame(height: 360).background { CardBackground() }
            NotInstalledScreen(id: "gallery-not-installed").frame(height: 320).background { CardBackground() }
        }
    }
}

struct GalleryWindows: View {
    static let rows = (0..<6).map { LicensesRow(name: ["Colima", "Lima", "Docker CLI", "QEMU", "SwiftUI Composable Architecture", "A part with a very long name that must wrap"][$0], licence: ["MIT", "Apache-2.0"][$0 % 2], text: "Permission is hereby granted, free of charge, to any person obtaining a copy of this software…") }
    var body: some View {
        VStack(alignment: .leading, spacing: CastleSpace.xl) {
            AboutView(AboutModel(release: "0.1.0", build: "12", links: [AboutLink("Source", URL(string: "https://example.com")!), AboutLink("Help", URL(string: "https://example.com/help")!)]))
                .clipShape(RoundedRectangle(cornerRadius: CastleRadius.card, style: .continuous))
            LicensesSheetView(LicensesSheetModel(rows: Self.rows, expanded: ["Lima"]))
                .clipShape(RoundedRectangle(cornerRadius: CastleRadius.card, style: .continuous))
        }
    }
}
