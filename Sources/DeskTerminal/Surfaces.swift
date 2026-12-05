import CastleDesign
import DeskKit
import SwiftUI

/// Pictures of the terminal for `CastleUIRender`: a fixed screen (the renderer cannot draw an AppKit view) in each state.
public enum TerminalSurfaces {
    private static let shell = [
        "Welcome to Ubuntu 24.04.3 LTS (colima default)",
        "",
        "colima:~$ docker ps",
        "CONTAINER ID   IMAGE          STATUS         NAMES",
        "3f2a9c1d7e10   nginx:1.27     Up 2 hours     shop-web-1",
        "9b1c44aa0c52   postgres:16    Up 2 hours     shop-db-1",
        "colima:~$ ",
    ]

    @MainActor
    private static func surface(_ id: String, state: TerminalState = .connected, size: Int = 13, title: String = "shop-web-1",
                                lines: [String], width: Double = 760, height: Double = 420) -> SnapshotSurface {
        SnapshotSurface(id: "terminal.\(id)", width: width, height: height) {
            let model = TerminalModel(title: title, settings: TerminalSettings(fontSize: size)) { _ in throw DeskError.notBuiltYet }
            model.showForPicture(state)
            return AnyView(PaletteRoot { TerminalPaneView(model: model, staticLines: lines) }.frame(width: width, height: height))
        }
    }

    @MainActor public static var surfaces: [SnapshotSurface] {
        let long = ["colima:~$ cat report.txt", String(repeating: "lorem-ipsum-dolor-sit-amet ", count: 14), "colima:~$ "]
        let many = ["colima:~$ seq 1 40"] + (1 ... 40).map(String.init) + ["colima:~$ "]
        return [
            surface("shell", lines: shell),
            surface("connecting", state: .connecting, lines: []),
            surface("exited", state: .exited(0), lines: shell + ["exit"]),
            surface("failed", state: .failed("container is not running"), lines: []),
            surface("big-text", size: 20, lines: shell),
            surface("long-line", title: "a-very-long-container-name-that-keeps-going-and-going-for-the-test-1", lines: long),
            surface("many-rows", lines: many),
        ]
    }
}
