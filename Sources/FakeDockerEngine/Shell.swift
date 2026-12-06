import Foundation

/// The tiny shell behind fake exec sessions: echo, ls, cat, pwd, cd, whoami, hostname, env, uname, exit.
struct FakeShell {
    var container: FakeContainer
    var cwd = "/"
    var lastExit = 0

    struct Output {
        var stdout = ""
        var stderr = ""
        var exit: Int?   // non-nil when the shell should end
    }

    static func tokenize(_ line: String) -> [String] {
        var out: [String] = []
        var cur = ""
        var quote: Character?
        var has = false
        for ch in line {
            if let q = quote {
                if ch == q { quote = nil } else { cur.append(ch) }
            } else if ch == "\"" || ch == "'" {
                quote = ch; has = true
            } else if ch == " " || ch == "\t" {
                if has || !cur.isEmpty { out.append(cur); cur = ""; has = false }
            } else {
                cur.append(ch)
            }
        }
        if has || !cur.isEmpty { out.append(cur) }
        return out
    }

    func resolve(_ p: String) -> String { FakeTree.normalize(p.hasPrefix("/") ? p : cwd + "/" + p) }

    mutating func run(_ line: String) -> Output {
        var result = Output()
        for part in line.split(separator: ";") {
            let o = runOne(String(part))
            result.stdout += o.stdout
            result.stderr += o.stderr
            if let e = o.exit { result.exit = e; break }
        }
        return result
    }

    mutating func runOne(_ line: String) -> Output {
        let t = Self.tokenize(line)
        guard let cmd = t.first else { return Output() }
        let args = Array(t.dropFirst())
        var o = Output()
        switch cmd {
        case "echo":
            var a = args
            var newline = true
            if a.first == "-n" { newline = false; a.removeFirst() }
            o.stdout = a.joined(separator: " ") + (newline ? "\n" : "")
            lastExit = 0
        case "pwd": o.stdout = cwd + "\n"; lastExit = 0
        case "whoami": o.stdout = "root\n"; lastExit = 0
        case "hostname": o.stdout = String(container.id.prefix(12)) + "\n"; lastExit = 0
        case "uname": o.stdout = "Linux\n"; lastExit = 0
        case "id": o.stdout = "uid=0(root) gid=0(root) groups=0(root)\n"; lastExit = 0
        case "env": o.stdout = (container.env + ["HOSTNAME=" + container.id.prefix(12), "HOME=/root"]).joined(separator: "\n") + "\n"; lastExit = 0
        case "cd":
            let target = resolve(args.first ?? "/")
            if FakeTree.directories(for: container).contains(target) { cwd = target; lastExit = 0 } else {
                o.stderr = "sh: cd: can't cd to \(args.first ?? ""): No such file or directory\n"; lastExit = 1
            }
        case "ls":
            let target = resolve(args.filter { !$0.hasPrefix("-") }.first ?? ".")
            if FakeTree.directories(for: container).contains(target) {
                let names = FakeTree.children(of: target, container: container).map { $0.name }
                o.stdout = names.isEmpty ? "" : names.joined(separator: "\n") + "\n"
                lastExit = 0
            } else if FakeTree.files(for: container)[target] != nil {
                o.stdout = (args.last ?? target) + "\n"; lastExit = 0
            } else {
                o.stderr = "ls: \(args.last ?? target): No such file or directory\n"; lastExit = 1
            }
        case "cat":
            for a in args {
                if let f = FakeTree.files(for: container)[resolve(a)] { o.stdout += String(decoding: f, as: UTF8.self); lastExit = 0 } else {
                    o.stderr += "cat: can't open '\(a)': No such file or directory\n"; lastExit = 1
                }
            }
        case "exit":
            let code = args.first.flatMap(Int.init) ?? lastExit
            o.exit = code
        case "true": lastExit = 0
        case "false": lastExit = 1
        default:
            o.stderr = "sh: \(cmd): not found\n"; lastExit = 127
        }
        return o
    }
}

extension FakeDockerHandler {
    static func isShell(_ cmd: [String]) -> Bool {
        guard let first = cmd.first else { return false }
        let base = first.split(separator: "/").last.map(String.init) ?? first
        return ["sh", "bash", "ash", "zsh"].contains(base)
    }

    func frame(_ stream: UInt8, _ text: String) -> [UInt8] {
        let payload = Array(text.utf8)
        let n = UInt32(payload.count)
        return [stream, 0, 0, 0, UInt8(n >> 24 & 255), UInt8(n >> 16 & 255), UInt8(n >> 8 & 255), UInt8(n & 255)] + payload
    }

    /// Serves one hijacked exec session until the shell exits or the peer closes.
    func serveExec(_ exec: FakeExec, container: FakeContainer, conn: FakeConnection) {
        var shell = FakeShell(container: container)
        let tty = exec.tty
        func emit(_ o: FakeShell.Output) {
            if tty {
                let text = (o.stdout + o.stderr).replacingOccurrences(of: "\n", with: "\r\n")
                if !text.isEmpty { conn.write(text) }
            } else {
                if !o.stdout.isEmpty { conn.write(frame(1, o.stdout)) }
                if !o.stderr.isEmpty { conn.write(frame(2, o.stderr)) }
            }
        }
        func prompt() { if tty { conn.write("\(shell.cwd) # ") } }
        func end(_ code: Int) {
            world.updateExec(exec.id) { $0.running = false; $0.exitCode = code }
            world.locked { world.emit("container", "exec_die", id: container.id, from: container.image, attributes: ["execID": exec.id, "exitCode": String(code)]) }
            conn.close()
        }

        // One-shot command: `sh -c "..."` or a direct command.
        let c = exec.cmd
        if !(Self.isShell(c) && c.count == 1) {
            let line: String
            if Self.isShell(c), c.count >= 3, c[1] == "-c" { line = c[2] } else { line = c.joined(separator: " ") }
            let o = shell.run(line)
            emit(o)
            end(o.exit ?? shell.lastExit)
            return
        }
        // Interactive shell.
        prompt()
        var line = ""
        while let bytes = conn.readRaw(timeoutMs: 250) {
            if world.isShutdown { break }
            for b in bytes {
                switch b {
                case 13, 10:
                    if tty { conn.write("\r\n") }
                    let o = shell.run(line)
                    line = ""
                    emit(o)
                    if let code = o.exit { end(code); return }
                    prompt()
                case 127, 8:
                    if !line.isEmpty { line.removeLast(); if tty { conn.write("\u{8} \u{8}") } }
                case 3:
                    line = ""
                    if tty { conn.write("^C\r\n") }
                    prompt()
                case 4:
                    if line.isEmpty { end(shell.lastExit); return }
                default:
                    if b >= 32 {
                        let ch = Character(UnicodeScalar(b))
                        line.append(ch)
                        if tty { conn.write(String(ch)) }
                    }
                }
            }
        }
        end(shell.lastExit)
    }
}
