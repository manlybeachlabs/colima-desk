import SwiftUI

// Error and not-installed screens (copied in shape from Castle's `ServiceUnavailableView`): what, in one sentence; one main action; the cause under Details.

public struct ErrorScreen: View {
    @Environment(\.palette) private var p
    let title: String
    let sentence: String
    let actionTitle: String
    let details: String?
    let id: String
    let action: () -> Void
    @State private var showsDetails: Bool
    public init(title: String, sentence: String, actionTitle: String = "Try Again", details: String? = nil, showsDetails: Bool = false, id: String, action: @escaping () -> Void = {}) {
        self.title = title; self.sentence = sentence; self.actionTitle = actionTitle; self.details = details; self.id = id; self.action = action; self._showsDetails = State(initialValue: showsDetails)
    }
    public var body: some View {
        VStack(spacing: CastleSpace.m) {
            Image(systemName: "exclamationmark.triangle").font(.system(size: 28)).foregroundStyle(p.orangeInk)
                .frame(width: 56, height: 56).background(RoundedRectangle(cornerRadius: CastleRadius.card, style: .continuous).fill(p.orangeBg)).accessibilityHidden(true)
            Text(title).font(.castle(.title, .semibold)).foregroundStyle(p.text).multilineTextAlignment(.center).fixedSize(horizontal: false, vertical: true).accessibilityAddTraits(.isHeader)
            Text(sentence).font(.castle(.body)).foregroundStyle(p.text2).multilineTextAlignment(.center).frame(maxWidth: 380).fixedSize(horizontal: false, vertical: true)
            HStack(spacing: CastleSpace.s) {
                Button(actionTitle, action: action).buttonStyle(.castle(.primary, size: .big)).accessibilityIdentifier("\(id)-action")
                if details != nil { Button(showsDetails ? "Hide Details" : "Details") { showsDetails.toggle() }.buttonStyle(.castle(.secondary, size: .big)).accessibilityIdentifier("\(id)-details") }
            }
            .padding(.top, CastleSpace.m)
            if showsDetails, let details {
                VStack(alignment: .trailing, spacing: CastleSpace.xs) {
                    Text(details).font(.system(size: CastleScale.caption, design: .monospaced)).foregroundStyle(p.text2).textSelection(.enabled)
                        .frame(maxWidth: .infinity, alignment: .leading).accessibilityIdentifier("\(id)-cause")
                    CopyButton("Copy", symbol: "doc.on.doc", id: "\(id)-copy") { Pasteboard.copy(details) }
                }
                .padding(CastleSpace.m).frame(maxWidth: 440).background { CardBackground() }
            }
        }
        .padding(.horizontal, CastleSpace.pageMargin).padding(.bottom, CastleSpace.xxl)
        .frame(maxWidth: .infinity, maxHeight: .infinity).background(p.page)
        .accessibilityElement(children: .contain).accessibilityIdentifier(id)
    }
}

/// Colima is not on this Mac: say so, show the one command and offer to look again.
public struct NotInstalledScreen: View {
    @Environment(\.palette) private var p
    let tool: String
    let command: String
    let id: String
    let checkAgain: () -> Void
    public init(tool: String = "Colima", command: String = "brew install colima", id: String, checkAgain: @escaping () -> Void = {}) { self.tool = tool; self.command = command; self.id = id; self.checkAgain = checkAgain }
    public var body: some View {
        VStack(spacing: CastleSpace.m) {
            Image(systemName: "shippingbox").font(.system(size: 28)).foregroundStyle(p.accentInk)
                .frame(width: 56, height: 56).background(RoundedRectangle(cornerRadius: CastleRadius.card, style: .continuous).fill(p.accentSoft)).accessibilityHidden(true)
            Text("\(tool) is not installed").font(.castle(.title, .semibold)).foregroundStyle(p.text).multilineTextAlignment(.center).accessibilityAddTraits(.isHeader)
            Text("Install it with Homebrew, then check again.").font(.castle(.body)).foregroundStyle(p.text2).multilineTextAlignment(.center).fixedSize(horizontal: false, vertical: true)
            HStack(spacing: CastleSpace.s) {
                Text(command).font(.system(size: CastleScale.body, design: .monospaced)).foregroundStyle(p.text).textSelection(.enabled).accessibilityIdentifier("\(id)-command")
                CopyButton("Copy", symbol: "doc.on.doc", id: "\(id)-copy") { Pasteboard.copy(command) }
            }
            .padding(.horizontal, CastleSpace.l).padding(.vertical, CastleSpace.s).background { CardBackground() }
            Button("Check Again", action: checkAgain).buttonStyle(.castle(.primary, size: .big)).accessibilityIdentifier("\(id)-check").padding(.top, CastleSpace.s)
        }
        .padding(.horizontal, CastleSpace.pageMargin).padding(.bottom, CastleSpace.xxl)
        .frame(maxWidth: .infinity, maxHeight: .infinity).background(p.page)
        .accessibilityElement(children: .contain).accessibilityIdentifier(id)
    }
}

/// Puts text on the general pasteboard (views that copy without going through a client, such as a `CopyButton`).
public enum Pasteboard {
    @discardableResult
    @MainActor public static func copy(_ text: String) -> Bool {
        let pb = NSPasteboard.general
        pb.clearContents()
        return pb.setString(text, forType: .string)
    }
}
