import Foundation

/// How the steps of a machine operation move: planned when it starts, each Colima step line starts its step (the ones before it are done),
/// success finishes all, a failure fails the running one. One rule for the live queue and the in-process fake (ux-r1-create-01, -03).
extension Array where Element == OperationStep {
    /// The steps an operation is expected to go through. A create always lists the download (a cached image makes it done at once);
    /// docker commands only when the machine becomes their target.
    /// - Parameter turningKubernetesOn: an edit that turns Kubernetes on lists its download (Colima downloads and installs k3s the first time;
    ///   when it is already there the step is done as soon as Kubernetes starts) (T3).
    public static func plan(_ kind: DeskOperation.Kind, kubernetes: Bool = false, activate: Bool = false, turningKubernetesOn: Bool = false) -> [OperationStep] {
        var steps: [MachineStep]
        switch kind {
        case .create: steps = [.download, .vm, .docker]
        case .start, .restart, .edit: steps = [.vm, .docker]
        case .stop, .delete, .pull, .prune: return []
        }
        if kubernetes && (turningKubernetesOn || kind == .create) { steps.append(.kubernetesDownload) }
        if kubernetes { steps.append(.kubernetes) }
        if activate && kind == .create { steps.append(.dockerCommands) }
        return steps.map { OperationStep(step: $0) }
    }

    /// `step` runs from `date`: every step before it is done, a step missing from the plan is added in its place.
    public mutating func begin(_ step: MachineStep, at date: Date) {
        if step == .dockerCommands {
            // Colima makes the Docker context while Docker still provisions (`Successfully created context "colima"` before `starting ...
            // context=docker`): the step keeps its place in the order and waits (one step runs at a time, never two spinners and
            // "step 3 of 4" beside a running step 4); its time counts from here and it is done with Colima's done. Only a planned step
            // takes the line (a start or a create that does not become docker's target lists no such step) (EV3-01, EV4-01).
            guard let target = firstIndex(where: { $0.step == .dockerCommands }), self[target].status == .waiting else { return }
            self[target].started = self[target].started ?? date
            return
        }
        if !contains(where: { $0.step == step }) {
            let order = MachineStep.allCases
            let rank = order.firstIndex(of: step) ?? order.count
            let index = firstIndex { (order.firstIndex(of: $0.step) ?? 0) > rank } ?? endIndex
            insert(OperationStep(step: step), at: index)
        }
        guard let target = firstIndex(where: { $0.step == step }), self[target].status != .running else { return }
        for i in indices where i < target && self[i].status != .done {
            self[i].status = .done
            self[i].started = self[i].started ?? date
            self[i].finished = date
        }
        for i in indices where i > target && self[i].status == .running && self[i].step != .dockerCommands {
            self[i].status = .waiting
        }
        self[target].status = .running
        self[target].started = self[target].started ?? date
        self[target].finished = nil
    }

    /// The operation succeeded: every step is done.
    public mutating func finishAll(at date: Date) {
        for i in indices where self[i].status != .done {
            self[i].status = .done
            self[i].started = self[i].started ?? date
            self[i].finished = date
        }
    }

    /// The operation failed: the running step failed (or the first one not done when none runs yet).
    public mutating func fail(at date: Date) {
        guard let i = firstIndex(where: { $0.status == .running }) ?? firstIndex(where: { $0.status != .done }) else { return }
        self[i].status = .failed
        self[i].started = self[i].started ?? date
        self[i].finished = date
    }
}
