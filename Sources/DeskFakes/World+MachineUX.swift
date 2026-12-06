import DeskKit
import Foundation

// Machine start and create with steps, like Colima 0.10.3 prints them (context=vm|docker|kubernetes), read the way the live queue reads
// them: tidy words, the steps of `OperationSteps`, a download bar on a create (ux-r1-create-01, -03, -04; D-038).
extension World {
    /// Runs the lines of a start (or create, edit, restart) of `name` into operation `op`, moving its steps. Throws `cancelled` when the
    /// operation is cancelled between two lines (the machine is left stopped). A create that activates makes `name` docker's target.
    func runMachineSteps(_ op: UUID, name: String, kind: DeskOperation.Kind) async throws {
        guard let index = machines.firstIndex(where: { $0.machine.name == name }) else { throw DeskError.machineNotFound(name) }
        let config = machines[index].config
        let kubernetes = machines[index].machine.kubernetes
        let activate = kind == .create && config.activate
        let runtime = machines[index].machine.runtime.rawValue
        setSteps(op, .plan(kind, kubernetes: kubernetes, activate: activate))
        var lines: [(String, MachineStep?, Double?)] = [("Starting colima [profile=\(name)]", nil, nil), ("Runtime: \(runtime)", nil, nil)]
        if kind == .create {
            // No terminal: one download line, the amount measured from the image file growing (DownloadAmount), no bar line.
            lines.append(("Downloading disk image…", .download, nil))
            lines += [0.25, 0.5, 0.75, 0.99].map { ("", MachineStep?.some(.download), Double?.some($0)) }
            lines.append(("Creating and starting the machine…", .vm, nil))
        } else {
            lines.append(("Starting the machine…", .vm, nil))
        }
        lines += [("Provisioning \(runtime)…", .docker, nil), ("Starting \(runtime)…", .docker, nil)]
        if kubernetes { lines += [("Provisioning kubernetes…", .kubernetes, nil), ("Starting kubernetes…", .kubernetes, nil)] }
        lines.append(("Done", nil, nil))
        for (text, step, fraction) in lines {
            await pause()
            if isCancelled(op) {
                setStatus(name, .stopped)
                throw DeskError(.cancelled, "Start of \(name) was cancelled")
            }
            guard let i = operations.firstIndex(where: { $0.id == op }) else { continue }
            if let fraction {
                let bytes = Int64(Double(DownloadAmount.expectedBytes) * fraction)
                operations[i].downloadedBytes = bytes
                operations[i].fraction = DownloadAmount.fraction(bytes)
            } else {
                operations[i].progress.append(text)
            }
            if let step { operations[i].steps.begin(step, at: Date()) }
            // Colima's `done`: every step is done before the command ends (the live queue does the same).
            if step == nil, text == "Done" { operations[i].steps.finishAll(at: Date()) }
            publishOperations()
        }
        if activate {
            let context = World.dockerContext(of: name)
            if !dockerContexts.contains(where: { $0.name == context.name }) {
                dockerContexts.append(context)
                dockerContexts.sort { $0.name < $1.name }
            }
            for c in dockerContexts.indices { dockerContexts[c].isCurrent = dockerContexts[c].name == context.name }
        }
        if let i = operations.firstIndex(where: { $0.id == op }) {
            operations[i].steps.finishAll(at: Date())
            publishOperations()
        }
    }

    private func setSteps(_ op: UUID, _ steps: [OperationStep]) {
        guard let i = operations.firstIndex(where: { $0.id == op }) else { return }
        operations[i].steps = steps
        publishOperations()
    }
}
