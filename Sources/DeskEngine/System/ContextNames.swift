/// Colima's context names: machine `default` has the contexts `colima`, any other machine `colima-<name>`.
public enum ContextNames {
    public static func context(forMachine machine: String) -> String {
        machine == "default" ? "colima" : "colima-\(machine)"
    }

    /// The machine a Colima context belongs to; nil for contexts that are not Colima's.
    public static func machine(forContext context: String) -> String? {
        if context == "colima" { return "default" }
        if context.hasPrefix("colima-"), context.count > "colima-".count { return String(context.dropFirst("colima-".count)) }
        return nil
    }
}
