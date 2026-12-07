import DeskKit
import Foundation
import Testing

/// T7: the person's choice for docker commands (spec docker-target, docs/test-cases-docker-target.md).
@Suite struct DockerChoiceTests {
    /// CASE-DTGT-01: a change made outside the app is followed; Colima's removal at a stop is not a choice; nothing while busy.
    @Test func CASE_DTGT_01_adoptRules() {
        let both = ["default", "colima", "colima-work"]
        // No choice yet: the Colima machine docker uses is taken; another app's context is not.
        #expect(DockerChoice.adopt(chosen: nil, current: "colima", contexts: both, chosenStatus: nil, busy: false) == .some("colima"))
        #expect(DockerChoice.adopt(chosen: nil, current: "orbstack", contexts: both, chosenStatus: nil, busy: false) == .none)
        // `docker context use colima-work` while default runs: the new choice.
        #expect(DockerChoice.adopt(chosen: "colima", current: "colima-work", contexts: both, chosenStatus: .running, busy: false) == .some("colima-work"))
        // `docker context use orbstack`: not Colima, the choice is cleared (Colima Desk keeps only Colima machines).
        #expect(DockerChoice.adopt(chosen: "colima", current: "orbstack", contexts: both + ["orbstack"], chosenStatus: .running, busy: false) == .some(nil))
        // Colima's stop removed `colima` and docker went to `default`: kept (the app writes the context back).
        #expect(DockerChoice.adopt(chosen: "colima", current: "default", contexts: ["default", "colima-work"], chosenStatus: .stopped, busy: false) == .none)
        // While an operation of the chosen machine runs, or it is starting or stopping: nothing.
        #expect(DockerChoice.adopt(chosen: "colima", current: "default", contexts: both, chosenStatus: .running, busy: true) == .none)
        #expect(DockerChoice.adopt(chosen: "colima", current: "default", contexts: both, chosenStatus: .starting, busy: false) == .none)
        // Already the choice: nothing.
        #expect(DockerChoice.adopt(chosen: "colima", current: "colima", contexts: both, chosenStatus: .running, busy: false) == .none)
    }

    /// CASE-DTGT-02: the chosen machine stopped with its context gone gets it back; never while busy, never for a running machine.
    @Test func CASE_DTGT_02_restoreRules() {
        #expect(DockerChoice.restores(chosen: "colima", contexts: ["default"], chosenStatus: .stopped, busy: false) == "default")
        #expect(DockerChoice.restores(chosen: "colima-work", contexts: ["default"], chosenStatus: .error, busy: false) == "work")
        #expect(DockerChoice.restores(chosen: "colima", contexts: ["default", "colima"], chosenStatus: .stopped, busy: false) == nil)
        #expect(DockerChoice.restores(chosen: "colima", contexts: ["default"], chosenStatus: .stopped, busy: true) == nil)
        #expect(DockerChoice.restores(chosen: "colima", contexts: ["default"], chosenStatus: .stopping, busy: false) == nil)
        #expect(DockerChoice.restores(chosen: "colima", contexts: ["default"], chosenStatus: nil, busy: false) == nil)   // deleted
        #expect(DockerChoice.restores(chosen: nil, contexts: ["default"], chosenStatus: .stopped, busy: false) == nil)
        // Only the chosen machine activates.
        #expect(DockerChoice.activates("default", chosen: "colima") && !DockerChoice.activates("work", chosen: "colima"))
        #expect(!DockerChoice.activates("default", chosen: nil))
    }

    /// CASE-DTGT-03: the words name only Colima machines; the waiting sentence and the log line.
    @Test func CASE_DTGT_03_wordsAndLog() {
        #expect(DockerTarget(contextName: "orbstack").words == "not Colima")
        #expect(DockerTarget(contextName: "colima", chosen: "colima").chosenMachine == "default")
        #expect(DockerTarget.waitingSentence(machine: "default") == "default is stopped. docker commands wait for it.")
        #expect(ColimaContextWords.description(profile: "default") == "colima")
        let line = DockerChoice.logLine("default", reason: "default is stopped, docker commands wait for it", at: Date(timeIntervalSince1970: 0))
        #expect(line.hasSuffix(" docker commands → default (default is stopped, docker commands wait for it)\n"))
        #expect(!line.contains("/Users/"))
    }
}
