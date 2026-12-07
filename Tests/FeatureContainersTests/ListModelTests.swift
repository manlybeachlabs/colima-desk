import DeskKit
import Foundation
import Testing
@testable import FeatureContainers

extension ContainersListTests {
    @Suite struct ListModelTests {
        let busy = ContainersSamples.busy

        @Test

        func CASE_CTRLIST_02_groupsAndLoose() {
            let content = ContainersListModel.content(busy, search: "", filter: .all)
            #expect(content.projects.map(\.name) == ["blog", "metrics", "shop"])
            #expect(content.projects.map { $0.containers.count } == [4, 4, 6])
            #expect(content.allLoose.count == 6)
            #expect(content.loose.map(\.name) == ["cache", "dev-ubuntu", "docs"])
            #expect(content.inactiveLoose.map(\.name) == ["hello-alpine", "scratch-node", "temp-alpine"])
            #expect(content.projects.last?.workingDir == "~/code/shop")
            #expect(ContainersListModel.groupSubtitle(content.projects[2]) == "5 of 6 running")
            #expect(ContainersListModel.subtitle(busy) == "14 running")
            let order = ContainersListModel.visibleOrder(content, collapsed: [])
            #expect(order.count == 3 + 20)
            #expect(ContainersListModel.visibleOrder(content, collapsed: [], inactiveShown: false).count == 3 + 17)
            #expect(order.first == .group("blog"))
        }

        @Test

        func CASE_CTRLIST_04_rowTone() {
            let named = { (name: String) -> Container in busy.first { $0.name == name }! }
            #expect(ContainersListModel.tone(named("shop-db-1")) == .green)
            #expect(ContainersListModel.tone(named("metrics-exporter-1")) == .orange)
            #expect(ContainersListModel.tone(named("metrics-proxy-1")) == .orange)
            #expect(ContainersListModel.tone(named("shop-migrate-1")) == .gray)
            #expect(ContainersListModel.stateWord(named("shop-migrate-1")) == "Stopped")
            #expect(ContainersListModel.imageSymbol("postgres:16") == "cylinder.split.1x2")
            #expect(ContainersListModel.imageSymbol("grafana/grafana:11.3.0") == "chart.xyaxis.line")
            #expect(ContainersListModel.imageSymbol("something:1") == "shippingbox")
            #expect(ContainersListModel.portText(PortBinding(hostPort: 8080, containerPort: 80)) == "8080→80/tcp")
            #expect(ContainersListModel.portText(PortBinding(hostPort: nil, containerPort: 5432)) == "5432/tcp")
            #expect(ContainersListModel.slug("My App.1") == "my-app-1")
        }

        @Test

        func CASE_CTRLIST_05_search() {
            let nginx = ContainersListModel.content(busy, search: "NGINX", filter: .all)
            #expect(nginx.projects.map(\.name) == ["blog", "metrics", "shop"])
            #expect(nginx.projects.allSatisfy { $0.containers.count == 1 })
            #expect(nginx.loose.map(\.name) == ["docs"])
            let blog = ContainersListModel.content(busy, search: "blog", filter: .all)
            #expect(blog.projects.map(\.name) == ["blog"] && blog.projects[0].containers.count == 4)
            #expect(ContainersListModel.content(busy, search: "zzz", filter: .all).isEmpty)
            #expect(ContainersListModel.content(busy, search: "  ", filter: .all).allLoose.count == 6)
        }

        @Test

        func CASE_CTRLIST_06_runningFilter() {
            let running = ContainersListModel.content(busy, search: "", filter: .running)
            #expect(running.projects.map { $0.containers.count } == [3, 3, 5])
            #expect(running.loose.count == 3)
            #expect(running.projects.flatMap(\.containers).allSatisfy { $0.state.isRunning })
            let stopped = busy.map { var c = $0; c.state = .exited; return c }
            #expect(ContainersListModel.content(stopped, search: "", filter: .running).isEmpty)
        }
    }
}
