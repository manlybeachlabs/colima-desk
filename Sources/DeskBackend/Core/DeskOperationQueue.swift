import DeskEngine
import DeskKit
import Foundation

/// What an operation's work reports while it runs: progress lines (Colima's `INFO[...]` lines, pull status) and a fraction when known.
public struct OperationReporter: Sendable {
    let send: @Sendable (DeskOperationQueue.Report) -> Void

    /// Adds a progress line (blank lines are dropped).
    public func line(_ text: String) {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        if !trimmed.isEmpty { send(.line(trimmed)) }
    }

    /// Sets the done fraction, 0...1.
    public func fraction(_ value: Double) { send(.fraction(min(max(value, 0), 1))) }

    /// A ProgressLine for the ports.
    public var progressLine: ProgressLine { { line($0) } }

    /// Reads one line Colima printed: its tidy words become the progress line, its step the operation's current step, its percentage the
    /// fraction. A download bar that redraws (`\r`) replaces its previous line instead of adding hundreds (ux-r1-create-03, -04, -12).
    public func colima(_ raw: String) {
        guard let read = ColimaOutputParser.progress(raw) else { return }
        send(.colima(read))
    }

    /// Bytes of the Linux image downloaded so far (the file growing in Colima's cache): the download step's amount and its bar.
    public func downloaded(_ bytes: Int64) { send(.download(bytes)) }

    /// The image file stopped growing at about its size: Colima unpacks and checks it ("Unpacking the Linux image…", no bar).
    public func unpacking() { send(.unpacking) }

    /// Why an edit restarts the machine (Kubernetes on or off): the pages say so.
    public func purpose(_ value: DeskOperation.Purpose) { send(.purpose(value)) }

    /// The steps the operation is expected to go through (a machine create or start); Colima's step lines move them.
    public func plan(_ steps: [OperationStep]) { send(.plan(steps)) }

    /// A ProgressLine that reads Colima's lines (machine operations).
    public var colimaLine: ProgressLine { { colima($0) } }
}

/// The operation queue: start, stop, restart, create, edit, delete, pull and prune run here, one at a time per machine, in the order
/// asked, each with its progress lines, and each can be cancelled (queued or running). Operations on different machines run side by
/// side. The list (running and the last finished ones) is published to every listener on each change.
public actor DeskOperationQueue {
    enum Report: Sendable {
        case line(String)
        case fraction(Double)
        case colima(ColimaOutputParser.Progress)
        case plan([OperationStep])
        case download(Int64)
        case unpacking
        case purpose(DeskOperation.Purpose)
    }

    /// Finished operations kept in the list.
    public let keepFinished: Int
    private var operations: [DeskOperation] = []
    private var cancellers: [UUID: @Sendable () -> Void] = [:]
    private var busy: Set<String> = []
    private var waiters: [String: [(id: UUID, continuation: CheckedContinuation<Void, any Error>)]] = [:]
    private var listeners: [UUID: AsyncStream<[DeskOperation]>.Continuation] = [:]
    /// Operations whose last progress line is a download bar (the next bar line replaces it).
    private var barLast: Set<UUID> = []

    public init(keepFinished: Int = 20) {
        self.keepFinished = keepFinished
    }

    // MARK: Reading

    /// The list now: running and queued operations and the last finished ones, oldest first.
    public var current: [DeskOperation] { operations }

    /// True while an operation runs or waits on `machine` (or any machine when nil).
    public func isActive(machine: String? = nil) -> Bool {
        operations.contains { !$0.state.isFinished && (machine == nil || $0.machine == machine) }
    }

    /// The list now and on every change, until the listener stops.
    public nonisolated func updates() -> AsyncStream<[DeskOperation]> {
        let (stream, continuation) = AsyncStream.makeStream(of: [DeskOperation].self, bufferingPolicy: .bufferingNewest(1))
        let id = UUID()
        Task { await self.listen(id, continuation) }
        continuation.onTermination = { _ in Task { await self.unlisten(id) } }
        return stream
    }

    private func listen(_ id: UUID, _ continuation: AsyncStream<[DeskOperation]>.Continuation) {
        listeners[id] = continuation
        continuation.yield(operations)
    }

    private func unlisten(_ id: UUID) { listeners[id] = nil }

    private func publish() {
        for listener in listeners.values { listener.yield(operations) }
    }

    // MARK: Running

    /// Queues an operation and returns its result once it has run. Throws a DeskError: the work's own error (the operation ends
    /// failed) or `cancelled` (it ends cancelled). Cancelling the calling task cancels the operation.
    public func run<T: Sendable>(_ kind: DeskOperation.Kind, machine: String, subject: String? = nil, id: UUID = UUID(),
                                 work: @escaping @Sendable (OperationReporter) async throws -> T) async throws(DeskError) -> T {
        operations.append(DeskOperation(id: id, kind: kind, machine: machine, subject: subject))
        trim()
        publish()
        let task = Task { try await self.execute(id, machine: machine, work: work) }
        cancellers[id] = { task.cancel() }
        do {
            return try await withTaskCancellationHandler { try await task.value } onCancel: { task.cancel() }
        } catch {
            throw DeskError.backend(error)
        }
    }

    /// Cancels a queued or running operation. A finished one stays as it is.
    public func cancel(_ id: UUID) throws(DeskError) {
        guard let operation = operations.first(where: { $0.id == id }) else { throw .operationNotFound(id) }
        guard !operation.state.isFinished else { return }
        cancellers[id]?()
    }

    private func execute<T: Sendable>(_ id: UUID, machine: String, work: @escaping @Sendable (OperationReporter) async throws -> T) async throws -> T {
        do {
            try await acquire(machine, id: id)
        } catch {
            finish(id, .cancelled, error: .cancelled)
            throw DeskError.cancelled
        }
        update(id) { $0.state = .running }
        // Reports go through one ordered stream into the operation, so lines keep their order.
        let (reports, sink) = AsyncStream.makeStream(of: Report.self)
        let reader = Task {
            for await report in reports { self.apply(report, to: id) }
        }
        let reporter = OperationReporter { sink.yield($0) }
        let outcome: Result<T, DeskError>
        do {
            outcome = .success(try await work(reporter))
        } catch {
            outcome = .failure(DeskError.backend(error))
        }
        sink.finish()
        await reader.value
        release(machine)
        switch outcome {
        case .success(let value):
            // The work finished: a cancel that came too late does not undo it, so the operation reads succeeded.
            finish(id, .succeeded, error: nil)
            return value
        case .failure(let error):
            let cancelled = error.code == .cancelled || Task.isCancelled
            finish(id, cancelled ? .cancelled : .failed, error: cancelled ? .cancelled : error)
            throw cancelled ? DeskError.cancelled : error
        }
    }

    private func apply(_ report: Report, to id: UUID) {
        update(id) {
            switch report {
            case .line(let text): $0.progress.append(text)
            case .fraction(let value): $0.fraction = value
            case .colima(let read):
                let isBar = read.fraction != nil && read.step == .download
                if isBar, barLast.contains(id), !$0.progress.isEmpty { $0.progress[$0.progress.count - 1] = read.text } else { $0.progress.append(read.text) }
                if let fraction = read.fraction { $0.fraction = min(max(fraction, 0), 1) }
                if isBar { barLast.insert(id) } else { barLast.remove(id) }
                if let step = read.step.flatMap({ MachineStep(rawValue: $0.rawValue) }) {
                    let wasDownloading = $0.steps.first(where: { $0.status == .running })?.step == .kubernetesDownload
                    $0.steps.begin(step, at: Date())
                    // Kubernetes is downloaded once its start begins: the amount and the bar go (the Linux image keeps its own rule).
                    if wasDownloading, step != .kubernetesDownload { $0.downloadedBytes = nil; $0.fraction = nil }
                }
                // Colima's `done`: every step is done now, while the command still closes (the page flips to Running here, item 5).
                // The stop an edit or restart runs first also prints `done`: that is not the end while no step has begun.
                if read.step == nil, read.text == "Done", $0.steps.contains(where: { $0.status != .waiting }) { $0.steps.finishAll(at: Date()) }
            case .plan(let steps):
                $0.steps = steps
            case .purpose(let value):
                $0.purpose = value
            case .download(let bytes):
                // The Linux image: only while no step after the download has started (a late read after the machine step began, or a file
                // growing later, must not take the download back).
                if let index = $0.steps.firstIndex(where: { $0.step == .download }),
                   $0.steps[(index + 1)...].allSatisfy({ $0.status == .waiting }) {
                    if $0.steps[index].status != .running { $0.steps.begin(.download, at: Date()) }
                    $0.downloadedBytes = bytes
                    $0.fraction = DownloadAmount.fraction(bytes)
                    $0.unpacking = false
                    return
                }
                // Kubernetes (k3s): only while its download step runs (Colima's `downloading and installing ... context=kubernetes` began
                // it); a file growing at any other time is not counted (T3).
                guard $0.steps.first(where: { $0.status == .running })?.step == .kubernetesDownload else { return }
                $0.downloadedBytes = bytes
                $0.fraction = KubernetesDownload.fraction(bytes)
            case .unpacking:
                // Only while the download is still the step.
                guard $0.downloadedBytes != nil, $0.steps.first(where: { $0.status == .running })?.step == .download else { return }
                $0.unpacking = true
                $0.fraction = nil
            }
        }
    }


    private func finish(_ id: UUID, _ state: DeskOperation.State, error: DeskError?) {
        cancellers[id] = nil
        barLast.remove(id)
        update(id) {
            $0.state = state
            $0.error = error
            if state == .succeeded { $0.fraction = 1; $0.steps.finishAll(at: Date()) }
            if state == .failed { $0.steps.fail(at: Date()) }
        }
        trim()
        publish()
    }

    private func update(_ id: UUID, _ change: (inout DeskOperation) -> Void) {
        guard let index = operations.firstIndex(where: { $0.id == id }) else { return }
        change(&operations[index])
        publish()
    }

    /// Drops the oldest finished operations beyond `keepFinished`.
    private func trim() {
        var finished = operations.filter(\.state.isFinished).count
        guard finished > keepFinished else { return }
        operations.removeAll { operation in
            guard operation.state.isFinished, finished > keepFinished else { return false }
            finished -= 1
            return true
        }
    }

    // MARK: One at a time per machine

    private func acquire(_ machine: String, id: UUID) async throws {
        try Task.checkCancellation()
        guard busy.contains(machine) else {
            busy.insert(machine)
            return
        }
        try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { continuation in
                waiters[machine, default: []].append((id, continuation))
            }
        } onCancel: {
            Task { await self.dropWaiter(id, machine: machine) }
        }
    }

    private func dropWaiter(_ id: UUID, machine: String) {
        guard let index = waiters[machine]?.firstIndex(where: { $0.id == id }) else { return }
        let waiter = waiters[machine]!.remove(at: index)
        waiter.continuation.resume(throwing: CancellationError())
    }

    private func release(_ machine: String) {
        if var queue = waiters[machine], !queue.isEmpty {
            let next = queue.removeFirst()
            waiters[machine] = queue
            next.continuation.resume()
        } else {
            busy.remove(machine)
            waiters[machine] = nil
        }
    }
}
