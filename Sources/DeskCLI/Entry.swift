import ArgumentParser

@available(macOS 26, *)
extension CDesk {
    /// Parses and runs `cdesk` with the asynchronous commands. Called by the `cdesk` main instead of `CDesk.main()`: from top-level
    /// code Swift picks ArgumentParser's synchronous `main()`, which stops with "Asynchronous root command needs availability annotation".
    public static func runMain(_ arguments: [String]? = nil) async {
        do {
            var command = try parseAsRoot(arguments)
            if var asyncCommand = command as? any AsyncParsableCommand {
                try await asyncCommand.run()
            } else {
                try command.run()
            }
        } catch {
            exit(withError: error)
        }
    }
}
