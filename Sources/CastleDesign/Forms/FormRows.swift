import SwiftUI
import UniformTypeIdentifiers

// Form rows for sheets and settings pages (copied in shape from Castle's `NewFormRow` and `FormKit`): a term at the left with an optional help line under it, the control at the right.
// Every row takes an `id` ("<page>-<control>") for UI automation; parts of a row add a suffix (`-minus`, `-plus`, `-field`). All controls are drawn here, so they look the same in an offscreen render.

/// The frame every row below shares.
public struct FormControlRow<Control: View>: View {
    @Environment(\.palette) private var p
    let term: String
    let help: String?
    let divider: Bool
    let control: Control
    public init(_ term: String, help: String? = nil, divider: Bool = true, @ViewBuilder control: () -> Control) { self.term = term; self.help = help; self.divider = divider; self.control = control() }
    public var body: some View {
        VStack(spacing: 0) {
            if divider { Rectangle().fill(p.sep).frame(height: p.increaseContrast ? 1 : 0.5).padding(.leading, CastleSpace.groupPadding) }
            HStack(alignment: .center, spacing: CastleSpace.m) {
                VStack(alignment: .leading, spacing: 1) {
                    Text(term).font(.castle(.body)).foregroundStyle(p.text).fixedSize(horizontal: false, vertical: true)
                    if let help { Text(help).font(.castle(.caption)).foregroundStyle(p.text2).fixedSize(horizontal: false, vertical: true) }
                }
                Spacer(minLength: CastleSpace.s)
                control
            }
            .padding(.horizontal, CastleSpace.groupPadding).padding(.vertical, CastleSpace.s)
            .frame(minHeight: CastleSpace.rowMinHeight)
        }
    }
}

/// Under a field: one sentence in plain words, orange for a problem, grey for a hint.
public struct ValidationMessage: View {
    @Environment(\.palette) private var p
    let text: String
    let isProblem: Bool
    public init(_ text: String, isProblem: Bool = true) { self.text = text; self.isProblem = isProblem }
    public var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: CastleSpace.xs) {
            if isProblem { Image(systemName: "exclamationmark.triangle.fill").font(.castle(.caption)).accessibilityHidden(true) }
            Text(text).fixedSize(horizontal: false, vertical: true)
        }
        .font(.castle(.caption)).foregroundStyle(isProblem ? p.orangeInk : p.text2)
        .padding(.horizontal, CastleSpace.xs)
        .accessibilityElement(children: .combine)
    }
}

/// A text field with its label above, a help line and a validation message under it.
public struct LabelledField: View {
    @Environment(\.palette) private var p
    let label: String
    let help: String?
    let placeholder: String
    @Binding var text: String
    let problem: String?
    let id: String
    public init(_ label: String, text: Binding<String>, placeholder: String = "", help: String? = nil, problem: String? = nil, id: String) {
        self.label = label; self._text = text; self.placeholder = placeholder; self.help = help; self.problem = problem; self.id = id
    }
    public var body: some View {
        VStack(alignment: .leading, spacing: CastleSpace.xs) {
            Text(label).font(.castle(.caption, .semibold)).foregroundStyle(p.text2).padding(.leading, CastleSpace.xs).accessibilityHidden(true)
            CastleField(placeholder, label: label, text: $text).accessibilityIdentifier("\(id)-field")
                .overlay { if problem != nil { Capsule().strokeBorder(p.orange, lineWidth: 1) } }
            if let problem { ValidationMessage(problem).accessibilityIdentifier("\(id)-problem") }
            else if let help { ValidationMessage(help, isProblem: false) }
        }
        .accessibilityElement(children: .contain).accessibilityIdentifier(id)
    }
}

/// A round button of the stepper and slider.
private struct StepButton: View {
    @Environment(\.palette) private var p
    let symbol: String, label: String, id: String, enabled: Bool, action: () -> Void
    var body: some View {
        Button(action: action) {
            Image(systemName: symbol).font(.castle(.body, .semibold)).foregroundStyle(enabled ? p.text : p.text3)
                .frame(width: 26, height: 26).background(Circle().fill(p.fill))
        }
        .buttonStyle(.plain).disabled(!enabled).accessibilityLabel(label).accessibilityIdentifier(id)
    }
}

/// A number with minus and plus: "CPUs   [–] 2 [+]". Dimmed at either limit.
public struct StepperRow: View {
    @Environment(\.palette) private var p
    let term: String
    let help: String?
    @Binding var value: Int
    let range: ClosedRange<Int>
    let step: Int
    let unit: String?
    let divider: Bool
    let id: String
    public init(_ term: String, value: Binding<Int>, in range: ClosedRange<Int>, step: Int = 1, unit: String? = nil, help: String? = nil, divider: Bool = true, id: String) {
        self.term = term; self._value = value; self.range = range; self.step = step; self.unit = unit; self.help = help; self.divider = divider; self.id = id
    }
    public var body: some View {
        FormControlRow(term, help: help, divider: divider) {
            HStack(spacing: CastleSpace.s) {
                StepButton(symbol: "minus", label: "Decrease \(term)", id: "\(id)-minus", enabled: value > range.lowerBound) { value = FormMath.stepped(value, by: -1, step: step, in: range) }
                Text(unit.map { "\(value) \($0)" } ?? "\(value)").font(.castle(.body, .medium).monospacedDigit()).foregroundStyle(p.text)
                    .frame(minWidth: 44).accessibilityIdentifier("\(id)-value")
                StepButton(symbol: "plus", label: "Increase \(term)", id: "\(id)-plus", enabled: value < range.upperBound) { value = FormMath.stepped(value, by: 1, step: step, in: range) }
            }
        }
        .accessibilityElement(children: .contain).accessibilityIdentifier(id)
    }
}

/// A slider with its value in words at the right: "Memory   ———o——— 4 GB".
public struct SliderRow: View {
    @Environment(\.palette) private var p
    let term: String
    let help: String?
    @Binding var value: Double
    let range: ClosedRange<Double>
    let step: Double
    let format: (Double) -> String
    let divider: Bool
    let id: String
    public init(_ term: String, value: Binding<Double>, in range: ClosedRange<Double>, step: Double = 1, help: String? = nil, divider: Bool = true, id: String, format: @escaping (Double) -> String = { "\(Int($0))" }) {
        self.term = term; self._value = value; self.range = range; self.step = step; self.help = help; self.divider = divider; self.id = id; self.format = format
    }
    public var body: some View {
        FormControlRow(term, help: help, divider: divider) {
            HStack(spacing: CastleSpace.m) {
                GeometryReader { geo in
                    let knob: CGFloat = 20, travel = max(geo.size.width - knob, 1), x = CGFloat(FormMath.fraction(value, in: range)) * travel
                    ZStack(alignment: .leading) {
                        Capsule().fill(p.fill2).frame(height: 6)
                        Capsule().fill(p.accent).frame(width: x + knob / 2, height: 6)
                        Circle().fill(p.segmentChosen).overlay(Circle().strokeBorder(p.sepStrong)).frame(width: knob, height: knob).offset(x: x)
                    }
                    .frame(height: geo.size.height).contentShape(Rectangle())
                    .gesture(DragGesture(minimumDistance: 0).onChanged { g in
                        let f = Double(min(max((g.location.x - knob / 2) / travel, 0), 1))
                        value = FormMath.snapped(range.lowerBound + f * (range.upperBound - range.lowerBound), step: step, in: range)
                    })
                }
                .frame(width: 180, height: 26)
                .accessibilityElement().accessibilityLabel(term).accessibilityValue(format(value)).accessibilityIdentifier("\(id)-slider")
                .accessibilityAdjustableAction { direction in
                    switch direction {
                    case .increment: value = FormMath.snapped(value + step, step: step, in: range)
                    case .decrement: value = FormMath.snapped(value - step, step: step, in: range)
                    @unknown default: break
                    }
                }
                Text(format(value)).font(.castle(.body, .medium).monospacedDigit()).foregroundStyle(p.text).frame(minWidth: 60, alignment: .trailing).accessibilityIdentifier("\(id)-value")
            }
        }
        .accessibilityElement(children: .contain).accessibilityIdentifier(id)
    }
}

/// The accent switch: a capsule with a knob. Drawn here so it also renders offscreen.
public struct CastleSwitch: View {
    @Environment(\.palette) private var p
    let isOn: Bool
    let label: String
    let toggle: () -> Void
    public init(isOn: Bool, label: String, toggle: @escaping () -> Void) { self.isOn = isOn; self.label = label; self.toggle = toggle }
    public var body: some View {
        Button(action: toggle) {
            Capsule().fill(isOn ? p.accent : p.fill2).frame(width: 40, height: 24)
                .overlay(alignment: isOn ? .trailing : .leading) { Circle().fill(p.segmentChosen).frame(width: 20, height: 20).padding(2) }
        }
        .buttonStyle(.plain).accessibilityLabel(label).accessibilityValue(isOn ? "on" : "off").accessibilityAddTraits(.isToggle)
    }
}

/// A term and a switch, with a help line.
public struct ToggleRow: View {
    let term: String
    let help: String?
    @Binding var isOn: Bool
    let divider: Bool
    let id: String
    public init(_ term: String, isOn: Binding<Bool>, help: String? = nil, divider: Bool = true, id: String) { self.term = term; self._isOn = isOn; self.help = help; self.divider = divider; self.id = id }
    public var body: some View {
        FormControlRow(term, help: help, divider: divider) { CastleSwitch(isOn: isOn, label: term) { isOn.toggle() }.accessibilityIdentifier(id) }
    }
}

/// A term and a two or three way choice.
public struct ChoiceRow: View {
    let term: String
    let help: String?
    let options: [String]
    @Binding var selection: Int
    let divider: Bool
    let id: String
    let segmentIDs: [String]?
    public init(_ term: String, options: [String], selection: Binding<Int>, help: String? = nil, divider: Bool = true, id: String, segmentIDs: [String]? = nil) {
        self.term = term; self.options = options; self._selection = selection; self.help = help; self.divider = divider; self.id = id; self.segmentIDs = segmentIDs
    }
    public var body: some View {
        FormControlRow(term, help: help, divider: divider) {
            SegmentedChoice(options, selection: selection, ids: segmentIDs) { selection = $0 }.accessibilityLabel(term).accessibilityIdentifier(id)
        }
    }
}

/// A folder, shown with its middle cut, and Choose… that asks the app for a folder.
public struct PathPickerRow: View {
    @Environment(\.palette) private var p
    let term: String
    let help: String?
    let path: String
    let placeholder: String
    let divider: Bool
    let id: String
    let choose: () -> Void
    public init(_ term: String, path: String, placeholder: String = "Not chosen", help: String? = nil, divider: Bool = true, id: String, choose: @escaping () -> Void) {
        self.term = term; self.path = path; self.placeholder = placeholder; self.help = help; self.divider = divider; self.id = id; self.choose = choose
    }
    public var body: some View {
        FormControlRow(term, help: help, divider: divider) {
            HStack(spacing: CastleSpace.s) {
                Text(path.isEmpty ? placeholder : FormMath.shortened(path: path)).font(.castle(.body)).foregroundStyle(path.isEmpty ? p.text3 : p.text2)
                    .lineLimit(1).truncationMode(.middle).frame(maxWidth: 260, alignment: .trailing).accessibilityIdentifier("\(id)-path")
                Button("Choose…", action: choose).buttonStyle(.castle(.secondary, size: .small)).fixedSize().accessibilityIdentifier("\(id)-choose")
            }
        }
        .accessibilityElement(children: .contain).accessibilityIdentifier(id)
    }
}

extension PathPickerRow {
    /// What Choose… may pick.
    public enum Pick: Sendable { case folder, file }

    /// The row with its own picker: Choose… opens the system's open panel and hands the chosen path to `picked`.
    public static func picking(_ term: String, path: String, placeholder: String = "Not chosen", help: String? = nil, divider: Bool = true,
                               pick: Pick = .folder, id: String, picked: @escaping (String) -> Void) -> some View {
        PathPickerHost(pick: pick, picked: picked) { open in
            PathPickerRow(term, path: path, placeholder: placeholder, help: help, divider: divider, id: id, choose: open)
        }
    }
}

/// Holds the open panel of a picking `PathPickerRow` (SwiftUI's file importer).
struct PathPickerHost<Row: View>: View {
    let pick: PathPickerRow.Pick
    let picked: (String) -> Void
    let row: (@escaping () -> Void) -> Row
    @State private var presented = false

    init(pick: PathPickerRow.Pick, picked: @escaping (String) -> Void, @ViewBuilder row: @escaping (@escaping () -> Void) -> Row) {
        self.pick = pick; self.picked = picked; self.row = row
    }

    var body: some View {
        row { presented = true }
            .fileImporter(isPresented: $presented, allowedContentTypes: pick == .folder ? [.folder] : [.item]) { result in
                if case let .success(url) = result { picked(url.path(percentEncoded: false)) }
            }
    }
}

// MARK: Sheet cards (OrbStack's sheet shape)

/// A grouped card inside a sheet (docs/contracts/sheets.md): radius 12, the sheet card fill, hairlines between rows.
/// `FormCard { SheetFormRow("Name") { TextField(…) } }`.
public struct FormCard<Content: View>: View {
    @Environment(\.palette) private var p
    let title: String?
    let content: Content
    public init(_ title: String? = nil, @ViewBuilder content: () -> Content) { self.title = title; self.content = content() }
    public var body: some View {
        VStack(alignment: .leading, spacing: CastleSpace.xs) {
            if let title { Text(title).font(.castle(.body, .semibold)).foregroundStyle(p.text).padding(.top, CastleSpace.s).accessibilityAddTraits(.isHeader) }
            VStack(spacing: 0) { content }
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(RoundedRectangle(cornerRadius: 12, style: .continuous).fill(p.sheetCard))
                .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).strokeBorder(p.cardRing, lineWidth: p.increaseContrast ? 1 : 0.5))
                .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
        }
    }
}

/// A row of a sheet card: the label at the left, the control at the right, 38 pt high (36 for a switch row); an optional grey help line under it.
/// (`FormRow` is taken by the settings rows; this is the sheet's row.)
public struct SheetFormRow<Control: View>: View {
    @Environment(\.palette) private var p
    let label: String
    let help: String?
    let divider: Bool
    let height: CGFloat
    let control: Control
    /// The row heights of OrbStack's sheets.
    public static var fieldHeight: CGFloat { 38 }
    public static var switchHeight: CGFloat { 36 }
    public init(_ label: String, help: String? = nil, divider: Bool = true, height: CGFloat = 38, @ViewBuilder control: () -> Control) {
        self.label = label; self.help = help; self.divider = divider; self.height = height; self.control = control()
    }
    public var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if divider { Rectangle().fill(p.sep).frame(height: p.increaseContrast ? 1 : 0.5).padding(.leading, CastleSpace.m) }
            HStack(spacing: CastleSpace.m) {
                Text(label).font(.castle(.body)).foregroundStyle(p.text).lineLimit(1)
                Spacer(minLength: CastleSpace.s)
                control
            }
            .padding(.horizontal, CastleSpace.m)
            .frame(minHeight: height)
            if let help {
                Text(help).font(.castle(.caption)).foregroundStyle(p.text2).fixedSize(horizontal: false, vertical: true)
                    .padding(.horizontal, CastleSpace.m).padding(.bottom, CastleSpace.s)
            }
        }
    }
}
