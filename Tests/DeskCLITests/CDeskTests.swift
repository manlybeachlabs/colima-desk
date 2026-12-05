import ArgumentParser
import DeskCLI
import Testing

@Suite struct CDeskTests {
    @Test func CASE_BKD_23_helpListsEveryArea() {
        let help = CDesk.helpMessage()
        for area in ["machines", "containers", "images", "volumes", "networks", "stats", "files", "kube", "context"] {
            #expect(help.contains("  \(area) "), "cdesk --help does not list \(area)")
        }
        #expect(help.contains("--json"))
    }

    @Test func CASE_BKD_23_jsonIsGlobal() throws {
        let command = try CDesk.parseAsRoot(["--json", "machines"])
        #expect((command as? MachinesCommand)?.global.json == true)
    }

    @Test func CASE_BKD_23_tableAlignsColumns() {
        #expect(Output.table(["NAME", "STATUS"], [["default", "Running"], ["w", "Stopped"]]) == "NAME     STATUS\ndefault  Running\nw        Stopped")
    }
}
