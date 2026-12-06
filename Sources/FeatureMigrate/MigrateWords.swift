import CastleDesign
import DeskKit
import Foundation

/// Every sentence of Migrate from Docker Desktop (synthesis §5 voice: plain, short, sentence case, each sentence ends with a stop; a machine
/// name keeps its case; Docker Desktop's context name is never printed).
public enum MigrateWords {
    public static let title = "Migrate from Docker Desktop"
    public static let message = "Copies images, volumes and containers from Docker Desktop to a Colima machine. Nothing in Docker Desktop is changed or deleted."
    public static let helpURL = URL(string: "https://github.com/abiosoft/colima/blob/main/docs/FAQ.md")!

    public static let finding = "Looking for Docker Desktop…"
    public static let reading = "Reading what Docker Desktop has…"
    public static let notInstalledTitle = "Docker Desktop is not installed"
    public static let notInstalledLine = "There is no Docker Desktop on this Mac to copy from."
    public static let notRunningTitle = "Docker Desktop is not running"
    public static let notRunningLine = "Open Docker Desktop, then Check Again."
    public static let noMachineTitle = "No Colima machine is running"
    public static let noMachineLine = "Start a machine in Machines, then Check Again."
    public static let readFailedTitle = "Couldn't read Docker Desktop"
    public static let nothingTitle = "Docker Desktop has nothing to copy"
    public static let nothingLine = "It has no images, volumes or containers."
    public static let checkAgain = "Check Again"
    public static let copyInto = "Copy into"
    public static let copy = "Copy"
    public static let cancel = "Cancel"
    public static let done = "Done"
    public static let tryAgain = "Try Again"
    public static let details = "Details"
    public static let hideDetails = "Hide Details"
    public static let stopping = "Stopping after this item…"
    public static let untouched = "Docker Desktop is only read. Its images, volumes and containers stay as they are."

    public static func kindTitle(_ kind: MigrationKind) -> String {
        switch kind {
        case .images: "Images"
        case .volumes: "Volumes"
        case .containers: "Containers"
        }
    }

    static func noun(_ kind: MigrationKind, _ count: Int) -> String {
        switch kind {
        case .images: count == 1 ? "image" : "images"
        case .volumes: count == 1 ? "volume" : "volumes"
        case .containers: count == 1 ? "container" : "containers"
        }
    }

    static func counted(_ kind: MigrationKind, _ count: Int) -> String { "\(count) \(noun(kind, count))" }

    /// The line under a kind's switch: "4 images · 734 MB, with their tags", "2 volumes · 57 MB, with their data",
    /// "3 containers, made stopped, on their networks"; with skips: "… 2 already on default."
    public static func kindLine(_ kind: MigrationKind, plan: MigrationPlan, skipped: Int, machine: String) -> String {
        let count = plan.count(kind)
        var line: String
        switch kind {
        case .images: line = "\(counted(kind, count)) · \(PlainSize.text(plan.bytes(kind))), with their tags."
        case .volumes: line = "\(counted(kind, count)) · \(PlainSize.text(plan.bytes(kind))), with their data."
        case .containers: line = "\(counted(kind, count)), made stopped, on their networks."
        }
        if skipped > 0 { line += " \(skipped) already on \(machine)." }
        return line
    }

    /// "Already on default, so skipped: nginx:1.27, postgres:16."
    public static func skipped(_ names: [String], machine: String) -> String {
        "Already on \(machine), so skipped: \(names.joined(separator: ", "))."
    }

    // MARK: Progress

    public static func copyingTitle(_ machine: String) -> String { "Copying to \(machine)" }

    /// Step words: label, running, done.
    public static func stepTitle(_ kind: MigrationKind, status: StepRow.Status, done: Int, total: Int, failed: Int, bytes: Int64) -> String {
        switch status {
        case .waiting:
            switch kind {
            case .images: return "Copy \(counted(kind, total))"
            case .volumes: return "Copy \(counted(kind, total))"
            case .containers: return "Create \(counted(kind, total))"
            }
        case .running:
            let amount = bytes > 0 ? " · \(PlainSize.text(bytes))" : ""
            switch kind {
            case .images: return "Copying images… \(done + 1) of \(total)\(amount)"
            case .volumes: return "Copying volumes… \(done + 1) of \(total)\(amount)"
            case .containers: return "Creating containers… \(done + 1) of \(total)"
            }
        case .done, .failed:
            let made = done - failed
            let verb = kind == .containers ? "created" : "copied"
            if failed == 0 { return "\(counted(kind, total)) \(verb)" }
            return "\(made) of \(counted(kind, total)) \(verb)"
        }
    }

    /// The footer total: "item 3 of 7".
    public static func total(_ index: Int, of count: Int) -> String { "item \(min(index + 1, count)) of \(count)" }

    // MARK: Result

    public static func resultTitle(machine: String, failed: Int, cancelled: Bool) -> String {
        if cancelled { return "Stopped copying to \(machine)" }
        return failed == 0 ? "Copied to \(machine)" : "Copied to \(machine), with problems"
    }

    /// "7 items copied. Find them in Containers, Images and Volumes." / "5 of 7 items copied."
    public static func resultLine(copied: Int, total: Int) -> String {
        let items = total == 1 ? "item" : "items"
        if copied == total { return "\(total) \(items) copied. They are on the Containers, Images and Volumes pages." }
        return "\(copied) of \(total) \(items) copied."
    }

    /// "redis:7 was not copied: Docker Desktop could not export it."
    public static func failed(_ name: String, kind: MigrationKind, message: String) -> String {
        let verb = kind == .containers ? "was not created" : "was not copied"
        let reason = message.hasSuffix(".") ? message : message + "."
        return "\(name) \(verb): \(reason)"
    }

    /// A failed item in plain words (EV3-05): the cause and what to do, from Docker's message; the message itself goes under Details.
    public struct Failure: Equatable, Sendable {
        /// "uploads was not copied: a file in it is too large for the copy."
        public var line: String
        /// "Stop the containers that use it in Docker Desktop, then Try Again."
        public var whatToDo: String
        /// Docker's own words, as written.
        public var details: String
    }

    /// The common failures named; any other keeps Docker's message as the cause.
    public static func failure(_ name: String, kind: MigrationKind, message: String, machine: String) -> Failure {
        let verb = kind == .containers ? "was not created" : "was not copied"
        let lower = message.lowercased()
        let noun = kind == .images ? "an image" : kind == .volumes ? "a volume" : "a container"
        let cause: String
        let todo: String
        if lower.contains("no space left") {
            cause = "\(machine)'s disk is full."
            todo = "Free space on \(machine) (delete images or volumes you no longer need) or give it a bigger disk in Machines, then Try Again."
        } else if lower.contains("write too long") || lower.contains("file too large") || lower.contains("too large") {
            cause = "a file in it is too large for the copy, or changed while it was copied."
            todo = "Stop the containers that use it in Docker Desktop, then Try Again."
        } else if lower.contains("cannot connect to the docker daemon") || lower.contains("connection refused") || lower.contains("docker desktop is not running")
                    || lower.contains("broken pipe") || lower.contains("connection reset") || lower.contains("unexpected eof") {
            cause = "Docker Desktop stopped during the copy."
            todo = "Open Docker Desktop, then Try Again."
        } else if lower.contains("already in use") || lower.contains("already exists") || lower.contains("conflict") {
            cause = "\(machine) already has \(noun) named \(name)."
            todo = "Rename or delete it on \(machine), then Try Again."
        } else {
            let reason = message.hasSuffix(".") ? message : message + "."
            return Failure(line: "\(name) \(verb): \(reason)", whatToDo: "Try Again; if it fails again, copy it by hand with docker.", details: message)
        }
        return Failure(line: "\(name) \(verb): \(cause)", whatToDo: todo, details: message)
    }

    public static func notCopied(_ names: [String]) -> String { "Not copied, as you stopped: \(names.joined(separator: ", "))." }
}
