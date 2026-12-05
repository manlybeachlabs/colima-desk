/// The Docker context a Colima machine owns is called `colima` (machine `default`) or `colima-<machine>`.
/// One helper for every feature (Settings, First run, Commands, Machines).
public enum DockerContextNaming {
    /// The machine a context belongs to; nil for a context Colima did not make.
    public static func machine(of contextName: String) -> String? {
        if contextName == "colima" { return "default" }
        if contextName.hasPrefix("colima-") { return String(contextName.dropFirst("colima-".count)) }
        return nil
    }

    /// The context of a machine.
    public static func contextName(of machine: String) -> String { machine == "default" ? "colima" : "colima-\(machine)" }
}
