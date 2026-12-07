import SwiftUI

// A confirm dialog (copied in shape from Castle's sheet footers): a title, one sentence of what happens, an optional checkbox (and an optional
// second one with a small note under it, as macOS's "Do not show this message again"), Cancel and the confirm button. Destructive confirms are
// red and Cancel takes Return.

public struct ConfirmCheckbox {
    public let title: String
    public let isOn: Bool
    public let set: (Bool) -> Void
    /// The end of the box's accessibility id: `<dialog id>-<suffix>` ("checkbox" for the first box).
    public let idSuffix: String
    public init(_ title: String, isOn: Bool, idSuffix: String = "checkbox", set: @escaping (Bool) -> Void) {
        self.title = title; self.isOn = isOn; self.idSuffix = idSuffix; self.set = set
    }
}

public struct ConfirmDialog: View {
    @Environment(\.palette) private var p
    let title: String
    let message: String
    let confirmTitle: String
    let cancelTitle: String
    let isDestructive: Bool
    let checkbox: ConfirmCheckbox?
    let secondCheckbox: ConfirmCheckbox?
    let note: String?
    let id: String
    let confirm: () -> Void
    let cancel: () -> Void
    public static let width: CGFloat = 380
    public init(_ title: String, message: String, confirmTitle: String, cancelTitle: String = "Cancel", isDestructive: Bool = false, checkbox: ConfirmCheckbox? = nil,
                secondCheckbox: ConfirmCheckbox? = nil, note: String? = nil, id: String, confirm: @escaping () -> Void, cancel: @escaping () -> Void) {
        self.title = title; self.message = message; self.confirmTitle = confirmTitle; self.cancelTitle = cancelTitle; self.isDestructive = isDestructive; self.checkbox = checkbox
        self.secondCheckbox = secondCheckbox; self.note = note; self.id = id; self.confirm = confirm; self.cancel = cancel
    }
    public var body: some View {
        VStack(alignment: .leading, spacing: CastleSpace.m) {
            Text(title).font(.castle(.callout, .semibold)).foregroundStyle(p.text).fixedSize(horizontal: false, vertical: true).accessibilityAddTraits(.isHeader)
            Text(message).font(.castle(.body)).foregroundStyle(p.text2).fixedSize(horizontal: false, vertical: true)
            if checkbox != nil || secondCheckbox != nil {
                VStack(alignment: .leading, spacing: CastleSpace.s) {
                    if let checkbox { box(checkbox) }
                    if let secondCheckbox { box(secondCheckbox) }
                    if let note {
                        // Under the boxes, in line with their words (a hidden box keeps the indent).
                        HStack(alignment: .firstTextBaseline, spacing: CastleSpace.s) {
                            Image(systemName: "square").font(.castle(.callout)).hidden().accessibilityHidden(true)
                            Text(note).font(.castle(.caption)).foregroundStyle(p.text2).fixedSize(horizontal: false, vertical: true)
                                .accessibilityIdentifier("\(id)-note")
                        }
                    }
                }
            }
            HStack(spacing: CastleSpace.s) {
                Spacer()
                Button(cancelTitle, action: cancel).buttonStyle(.castle(.secondary)).keyboardShortcut(.cancelAction).accessibilityIdentifier("\(id)-cancel")
                Button(confirmTitle, action: confirm).buttonStyle(.castle(isDestructive ? .destructiveSolid : .primary)).accessibilityIdentifier("\(id)-confirm")
            }
            .padding(.top, CastleSpace.xs)
        }
        .padding(CastleSpace.xl)
        .frame(width: Self.width)
        .background(RoundedRectangle(cornerRadius: CastleRadius.container, style: .continuous).fill(p.card))
        .overlay(RoundedRectangle(cornerRadius: CastleRadius.container, style: .continuous).strokeBorder(p.sep))
        .accessibilityElement(children: .contain).accessibilityIdentifier(id)
    }

    private func box(_ checkbox: ConfirmCheckbox) -> some View {
        Button { checkbox.set(!checkbox.isOn) } label: {
            HStack(spacing: CastleSpace.s) {
                Image(systemName: checkbox.isOn ? "checkmark.square.fill" : "square").font(.castle(.callout)).foregroundStyle(checkbox.isOn ? p.accent : p.text2)
                Text(checkbox.title).font(.castle(.body)).foregroundStyle(p.text)
            }
        }
        .buttonStyle(.plain).accessibilityAddTraits(.isToggle).accessibilityValue(checkbox.isOn ? "on" : "off").accessibilityIdentifier("\(id)-\(checkbox.idSuffix)")
    }
}

extension View {
    /// Shows `dialog` centred over a scrim while `isPresented`.
    public func confirmOverlay<D: View>(isPresented: Bool, @ViewBuilder _ dialog: () -> D) -> some View {
        modifier(ConfirmOverlay(isPresented: isPresented, dialog: dialog()))
    }
}

struct ConfirmOverlay<D: View>: ViewModifier {
    @Environment(\.palette) private var p
    let isPresented: Bool
    let dialog: D
    func body(content: Content) -> some View {
        content.overlay { if isPresented { ZStack { p.scrim; dialog }.transition(.opacity) } }
    }
}
