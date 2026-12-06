import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// The Pull Image sheet: a field that searches and takes any reference, a tag picker, and one bar per layer.
public struct PullSheetView: View {
    @Bindable var store: StoreOf<PullFeature>
    @Environment(\.palette) private var p

    public init(store: StoreOf<PullFeature>) {
        self.store = store
    }

    public var body: some View {
        SheetSurface(title: "Pull Image", width: 560) {
            VStack(alignment: .leading, spacing: CastleSpace.m) {
                switch store.phase {
                case .form: form
                case .pulling: progress
                case let .done(reference): done(reference)
                case let .failed(message): failed(message)
                }
            }
            .frame(minHeight: 220, alignment: .topLeading)
        } footer: {
            footer
        }
        .accessibilityElement(children: .contain).accessibilityIdentifier("images-pull-sheet")
    }

    // MARK: Form

    private var form: some View {
        VStack(alignment: .leading, spacing: CastleSpace.m) {
            LabelledField("Image", text: $store.reference.sending(\.referenceChanged), placeholder: "nginx, postgres:16 or ghcr.io/acme/app:2.0",
                          help: "Search Docker Hub, or type any image name with an optional tag", problem: problem, id: "images-pull-reference")
            if store.isSearching && store.results.isEmpty {
                HStack(spacing: CastleSpace.s) { IndeterminateMeter().frame(width: 80); Text("Searching Docker Hub…").font(.castle(.caption)).foregroundStyle(p.text2) }
            }
            if let notice = store.hubNotice {
                Text(notice).font(.castle(.caption)).foregroundStyle(p.text2)
                    .accessibilityIdentifier("images-pull-offline")
            }
            if !store.results.isEmpty { results }
            if !store.tags.isEmpty && store.results.isEmpty { tagPicker }
        }
    }

    private var problem: String? {
        if case let .problem(text) = store.check { return text }
        return nil
    }

    private var results: some View {
        VStack(spacing: 0) {
            ForEach(Array(store.results.enumerated()), id: \.element.id) { index, result in
                Button { store.send(.resultTapped(result)) } label: {
                    HStack(alignment: .firstTextBaseline, spacing: CastleSpace.s) {
                        VStack(alignment: .leading, spacing: 1) {
                            HStack(spacing: CastleSpace.xs) {
                                Text(result.name).font(.castle(.body, .medium)).foregroundStyle(p.text).lineLimit(1)
                                if result.isOfficial { Badge("Official", tone: .accent) }
                            }
                            Text(result.summary).font(.castle(.caption)).foregroundStyle(p.text2).lineLimit(1).truncationMode(.tail)
                        }
                        Spacer(minLength: CastleSpace.s)
                        Label(starText(result.stars), systemImage: "star").labelStyle(.titleAndIcon).font(.castle(.caption)).foregroundStyle(p.text3)
                    }
                    .padding(.horizontal, CastleSpace.m).padding(.vertical, CastleSpace.s)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityIdentifier("images-pull-result-\(index)")
                if index < store.results.count - 1 { Rectangle().fill(p.sep).frame(height: 1) }
            }
        }
        .background { CardBackground() }
        .clipShape(RoundedRectangle(cornerRadius: CastleRadius.card, style: .continuous))
        .accessibilityElement(children: .contain).accessibilityIdentifier("images-pull-results")
    }

    private func starText(_ stars: Int) -> String {
        stars >= 1000 ? "\(PlainSize.number(Double(stars) / 1000, fractionDigits: 0))K" : "\(stars)"
    }

    private var tagPicker: some View {
        FormControlRow("Tag", help: "\(store.repository) has \(ImagesFormat.count(store.tags.count, "tag"))", divider: false) {
            Picker("Tag", selection: Binding(get: { store.selectedTag ?? "" }, set: { store.send(.tagPicked($0)) })) {
                if let tag = store.selectedTag, !store.tags.contains(tag) { Text(tag).tag(tag) }
                if store.selectedTag == nil { Text("latest (default)").tag("") }
                ForEach(store.tags, id: \.self) { Text($0).tag($0) }
            }
            .labelsHidden().frame(width: 180)
            .accessibilityIdentifier("images-pull-tags")
        }
        .background { CardBackground() }
        .clipShape(RoundedRectangle(cornerRadius: CastleRadius.card, style: .continuous))
    }

    // MARK: Progress

    private var progress: some View {
        VStack(alignment: .leading, spacing: CastleSpace.m) {
            VStack(alignment: .leading, spacing: CastleSpace.xs) {
                Text("Pulling \(store.reference)").font(.castle(.callout, .semibold)).foregroundStyle(p.text).lineLimit(1).truncationMode(.middle)
                Text(store.overall).font(.castle(.body)).foregroundStyle(p.text2).lineLimit(1).truncationMode(.middle)
                if let overall = store.overallFraction { Meter(overall) } else { IndeterminateMeter() }
            }
            .accessibilityElement(children: .contain).accessibilityIdentifier("images-pull-overall")
            layerList
        }
    }

    private var layerList: some View {
        VStack(spacing: 0) {
            if store.layers.isEmpty {
                Text("Waiting for the first layer…").font(.castle(.body)).foregroundStyle(p.text2).padding(CastleSpace.m).frame(maxWidth: .infinity, alignment: .leading)
            }
            ForEach(Array(store.layers.enumerated()), id: \.element.id) { index, layer in
                HStack(spacing: CastleSpace.m) {
                    Text(layer.id).font(.system(size: CastleScale.caption, design: .monospaced)).foregroundStyle(p.text2).frame(width: 110, alignment: .leading)
                    if let f = layer.fraction { Meter(f) } else { IndeterminateMeter() }
                    Text(layerText(layer)).font(.castle(.caption)).foregroundStyle(layer.isDone ? p.greenInk : p.text2).frame(width: 150, alignment: .trailing).lineLimit(1)
                }
                .padding(.horizontal, CastleSpace.m).padding(.vertical, CastleSpace.s)
                .accessibilityElement(children: .combine)
                .accessibilityIdentifier("images-pull-layer-\(layer.id)")
                if index < store.layers.count - 1 { Rectangle().fill(p.sep).frame(height: 1) }
            }
        }
        .background { CardBackground() }
        .clipShape(RoundedRectangle(cornerRadius: CastleRadius.card, style: .continuous))
    }

    private func layerText(_ layer: PullFeature.Layer) -> String {
        if layer.isDone { return "Done" }
        if layer.status == "Downloading", let c = layer.current, let t = layer.total { return "\(PlainSize.megabytes(c)) of \(PlainSize.megabytes(t))" }
        if layer.status == "Pulling fs layer" || layer.status == "Waiting" { return "Waiting" }
        return layer.status
    }

    private func done(_ reference: String) -> some View {
        NoticeBox(tint: .green) {
            VStack(alignment: .leading, spacing: CastleSpace.xs) {
                Text("Pulled \(reference)").font(.castle(.callout, .semibold)).foregroundStyle(p.text).lineLimit(2)
                Text("It is in the list now.").font(.castle(.body)).foregroundStyle(p.text2)
            }
        }
        .accessibilityElement(children: .contain).accessibilityIdentifier("images-pull-done")
    }

    private func failed(_ message: String) -> some View {
        let words = Self.failureWords(reference: store.reference, message: message)
        return VStack(alignment: .leading, spacing: CastleSpace.m) {
            NoticeBox(tint: .red) {
                VStack(alignment: .leading, spacing: CastleSpace.xs) {
                    Text(words.title).font(.castle(.body, .semibold)).foregroundStyle(p.text).lineLimit(2).truncationMode(.middle)
                        .accessibilityIdentifier("images-pull-error-title")
                    Text(words.line).font(.castle(.body)).foregroundStyle(p.text2).fixedSize(horizontal: false, vertical: true)
                        .accessibilityIdentifier("images-pull-error-line")
                }
            }
            .accessibilityElement(children: .contain).accessibilityIdentifier("images-pull-error")
            // Docker's own words, for whoever needs them.
            DisclosureGroup("Details") {
                Text(message).font(.castle(.caption)).foregroundStyle(p.text2).fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
                    .frame(maxWidth: .infinity, alignment: .leading).accessibilityIdentifier("images-pull-error-details")
            }
            .font(.castle(.caption)).foregroundStyle(p.text2)
        }
    }

    /// Plain words for a failed pull (synthesis §5): a missing or private image says "Can't find <ref>" with the next step; anything else
    /// "Couldn't pull <ref>"; Docker's raw text goes under Details.
    static func failureWords(reference: String, message: String) -> (title: String, line: String) {
        let text = message.lowercased()
        let missing = ["repository does not exist", "pull access denied", "manifest unknown", "not found", "requested access to the resource is denied"]
        if missing.contains(where: text.contains) {
            return ("Can't find \(reference)", "Check the name, or sign in with docker login for a private image.")
        }
        let offline = ["no such host", "timeout", "timed out", "connection refused", "network is unreachable", "i/o timeout", "tls handshake"]
        if offline.contains(where: text.contains) {
            return ("Couldn't pull \(reference)", "Check your internet connection and try again.")
        }
        return ("Couldn't pull \(reference)", "Open Details for Docker's message, then try again.")
    }

    // MARK: Footer

    @ViewBuilder private var footer: some View {
        Spacer()
        switch store.phase {
        case .form:
            Button("Cancel") { store.send(.closeTapped) }.buttonStyle(.castle(.secondary)).keyboardShortcut(.cancelAction).accessibilityIdentifier("images-pull-close")
            Button("Pull") { store.send(.pullTapped) }.buttonStyle(.castle(.primary)).keyboardShortcut(.defaultAction).disabled(!store.canPull).accessibilityIdentifier("images-pull-start")
        case .pulling:
            Button("Cancel") { store.send(.cancelTapped) }.buttonStyle(.castle(.secondary)).keyboardShortcut(.cancelAction).accessibilityIdentifier("images-pull-cancel")
        case .done:
            Button("Done") { store.send(.closeTapped) }.buttonStyle(.castle(.primary)).keyboardShortcut(.defaultAction).accessibilityIdentifier("images-pull-close")
        case .failed:
            Button("Cancel") { store.send(.closeTapped) }.buttonStyle(.castle(.secondary)).keyboardShortcut(.cancelAction).accessibilityIdentifier("images-pull-close")
            Button("Try Again") { store.send(.retryTapped) }.buttonStyle(.castle(.primary)).keyboardShortcut(.defaultAction).accessibilityIdentifier("images-pull-retry")
        }
    }
}
