import SwiftUI

// The Licences sheet (copied in shape from Castle's `LicensesSheetView`, which listed system terms; this one lists the open source parts): one row each with name, licence and Show text.

public struct LicensesRow: Equatable, Identifiable, Sendable {
    public var name: String
    public var licence: String
    public var text: String
    public var id: String { name }
    public init(name: String, licence: String, text: String) { self.name = name; self.licence = licence; self.text = text }
}

public struct LicensesSheetModel: Equatable, Sendable {
    public var rows: [LicensesRow]
    public var expanded: Set<String>
    public init(rows: [LicensesRow], expanded: Set<String> = []) { self.rows = rows; self.expanded = expanded }
    public static let intro = "Colima Desk is built on these open source parts. Each keeps its own licence."
    public mutating func toggle(_ name: String) { if expanded.contains(name) { expanded.remove(name) } else { expanded.insert(name) } }
    public func isExpanded(_ name: String) -> Bool { expanded.contains(name) }
}

public struct LicensesSheetView: View {
    @Environment(\.palette) private var p
    let model: LicensesSheetModel
    let toggle: (String) -> Void
    let close: () -> Void
    public init(_ model: LicensesSheetModel, toggle: @escaping (String) -> Void = { _ in }, close: @escaping () -> Void = {}) { self.model = model; self.toggle = toggle; self.close = close }
    public var body: some View {
        SheetSurface(title: "Licences", width: 560, content: {
            VStack(alignment: .leading, spacing: CastleSpace.s) {
                Text(LicensesSheetModel.intro).font(.castle(.caption)).foregroundStyle(p.text2).fixedSize(horizontal: false, vertical: true).padding(.horizontal, CastleSpace.s)
                CastleScroll {
                    FormGroup {
                        ForEach(Array(model.rows.enumerated()), id: \.element.id) { index, row in
                            VStack(alignment: .leading, spacing: CastleSpace.s) {
                                HStack(spacing: CastleSpace.m) {
                                    Text(row.name).font(.castle(.body)).foregroundStyle(p.text).lineLimit(2)
                                    Badge(row.licence)
                                    Spacer(minLength: CastleSpace.s)
                                    Button(model.isExpanded(row.name) ? "Hide text" : "Show text") { toggle(row.name) }.buttonStyle(.castle(.secondary, size: .small)).fixedSize()
                                        .accessibilityLabel("\(model.isExpanded(row.name) ? "Hide" : "Show") licence text of \(row.name)").accessibilityIdentifier("licences-toggle-\(index)")
                                }
                                if model.isExpanded(row.name) {
                                    Text(row.text).font(.system(size: CastleScale.caption, design: .monospaced)).foregroundStyle(p.text2).textSelection(.enabled)
                                        .fixedSize(horizontal: false, vertical: true).accessibilityIdentifier("licences-text-\(index)")
                                }
                            }
                            .padding(.horizontal, CastleSpace.groupPadding).padding(.vertical, CastleSpace.s).frame(maxWidth: .infinity, alignment: .leading).frame(minHeight: CastleSpace.rowMinHeight)
                            .overlay(alignment: .top) { if index > 0 { Rectangle().fill(p.sep).frame(height: p.increaseContrast ? 1 : 0.5).padding(.leading, CastleSpace.groupPadding) } }
                            .accessibilityElement(children: .contain).accessibilityIdentifier("licences-row-\(index)")
                        }
                    }
                }
                .frame(maxHeight: 420)
            }
        }, footer: {
            Spacer()
            Button("Done", action: close).buttonStyle(.castle(.primary, size: .cta)).closesOnEscape(close).accessibilityIdentifier("licences-done")
        })
    }
}
