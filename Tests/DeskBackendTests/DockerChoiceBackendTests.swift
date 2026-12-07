import DeskBackend
import DeskKit
import Foundation
import Testing

/// T7 in the backend: the choice is stored by every switch, the chosen machine activates on start, restart and edit, its context is
/// written back after its stop, and its delete clears the choice (docs/test-cases-docker-target.md).
@Suite struct DockerChoiceBackendTests {
    /// CASE-DTGT-06: every useDocker of the live client stores the choice (chip popover, banner, Settings, Machines and cdesk all go
    /// through it); a context that is not Colima's clears it.
    @Test func CASE_DTGT_06_switchStoresChoice() async throws {
        let rig = Rig()
        let context = rig.clients.context
        _ = try await context.useMachineContext("colima")
        #expect(await context.chosenDocker() == "colima")
        try await context.useDocker("default")
        #expect(await context.chosenDocker() == nil)
        await context.rememberDocker("colima-work")
        #expect(await rig.system.choice == "colima-work")
    }

    /// CASE-DTGT-07: start, restart and edit of the chosen machine pass --activate=true; every other machine keeps --activate=false.
    @Test func CASE_DTGT_07_activateOnlyTheChosen() async throws {
        let rig = Rig()
        await rig.system.setChoice("colima-work")
        let machines = rig.clients.machines
        try await machines.start("work")
        try await machines.restart("work")
        try await machines.edit(MachineConfig(name: "work", cpus: 3, kubernetes: true))
        try await machines.edit(MachineConfig(name: "work", cpus: 3, kubernetes: false))
        try await machines.restart("default")
        try await machines.edit(MachineConfig(name: "default", cpus: 2))
        #expect(await rig.colima.activations == ["start:work:true", "restart:work:true", "config:work:true", "config:work:true",
                                                 "restart:default:false", "config:default:false"])
    }

    /// CASE-DTGT-08: the chosen machine's stop keeps the choice and writes its context back, current; another machine's stop does not.
    @Test func CASE_DTGT_08_stopKeepsTheChoice() async throws {
        let rig = Rig()
        await rig.system.setChoice("colima")
        try await rig.clients.machines.start("work")
        try await rig.clients.machines.stop("work")
        #expect(await rig.system.restored.isEmpty)
        await rig.system.removeContext("colima")          // what Colima's stop does to docker
        try await rig.clients.machines.stop("default")
        #expect(await rig.system.restored == ["colima"])
        #expect(await rig.system.currentDocker == "colima")
        #expect(await rig.system.choice == "colima")
        let stop = await rig.clients.operations.current().last { $0.kind == .stop && $0.machine == "default" }
        #expect(stop?.progress.contains("docker commands → default (kept while it is stopped)") == true)
    }

    /// CASE-DTGT-09: deleting the chosen machine clears the choice; deleting another keeps it.
    @Test func CASE_DTGT_09_deleteClearsTheChoice() async throws {
        let rig = Rig()
        await rig.system.setChoice("colima-work")
        try await rig.clients.machines.delete("default", false)
        #expect(await rig.system.choice == "colima-work")
        try await rig.clients.machines.delete("work", false)
        #expect(await rig.system.choice == nil)
    }

    /// CASE-DTGT-10: a create with "docker commands use it" checked is the person's choice; unchecked keeps the old one.
    @Test func CASE_DTGT_10_createWithActivateIsAChoice() async throws {
        let rig = Rig()
        await rig.system.setChoice("colima")
        try await rig.clients.machines.create(MachineConfig(name: "dev", activate: false))
        #expect(await rig.system.choice == "colima")
        try await rig.clients.machines.create(MachineConfig(name: "box", activate: true))
        #expect(await rig.system.choice == "colima-box")
    }

    /// CASE-DTGT-11: when Colima says done but docker's context is not the chosen machine's, the app switches it and says so.
    @Test func CASE_DTGT_11_switchesWhenColimaDidNot() async throws {
        let rig = Rig()
        await rig.system.setChoice("colima")
        await rig.system.setCurrent("default")               // the fake Colima does not switch docker
        try await rig.clients.machines.restart("default")
        #expect(await rig.system.currentDocker == "colima")
        let op = await rig.clients.operations.current().last { $0.kind == .restart }
        #expect(op?.progress.contains("docker commands → default (switched by Colima Desk after the start)") == true)
    }
}
