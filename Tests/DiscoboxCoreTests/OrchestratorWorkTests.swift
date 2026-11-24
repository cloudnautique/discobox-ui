import Foundation
import Testing
@testable import DiscoboxCore

@Test func orchestratorInboxUsesFactoryRefsAndRealParentage() throws {
    func box(_ id: String, host: String = "local", parent: String? = nil, tags: [String: String] = [:], archived: Bool = false) throws -> ConnectedBox {
        var data: [String: Any] = ["id": id, "displayName": id, "projectId": "p", "config": [:],
                                   "runtime": ["state": archived ? "archived" : "ready"], "meta": ["tags": tags]]
        data["parentSandboxId"] = parent
        let box = try JSONDecoder().decode(Sandbox.self, from: JSONSerialization.data(withJSONObject: data))
        return .init(location: .init(connection: host, box: id), computer: host, box: box, needsAttention: false)
    }
    let tags = ["repo": "sample/app", "issue": "12"]
    let triage = try box("triage", parent: "lead", tags: tags),
        delivery = try box("delivery", parent: "lead", tags: tags.merging(["pr": "18", "ready": ""]) { _, new in new }),
        verify = try box("verify", parent: "delivery", tags: ["needs-input": ""]),
        remote = try box("triage", host: "laptop", parent: "lead", tags: tags),
        standalone = try box("review", tags: ["repo": "sample/notes", "pr": "18", "ready": ""]),
        bad = try box("unsafe", tags: ["repo": "../escape", "pr": "10"])
    let boxes = try [remote, verify, box("lead"), delivery, standalone, triage, bad,
                                                 box("retired", parent: "lead", tags: tags, archived: true)]
    let groups = OrchestratorWork.groups(in: boxes)
    let families = OrchestratorFamily.families(in: boxes)
    let lead = try #require(families.first)
    #expect(lead.lead.box.id == "lead" && lead.taskCount == 3)
    #expect(lead.contains(verify.id) && !lead.contains(remote.id))
    #expect(lead.work.count == 2 && lead.state == .needsYou)
    #expect(groups.count == 5)
    let work = try #require(groups.first)
    #expect(work.state == .needsYou && work.orchestrator.location.box == "lead")
    #expect(Set(work.boxes.map(\.id)) == Set([triage.id, delivery.id, verify.id]))
    #expect(work.title == "sample/app #12" && work.pullRequests == [18])
    #expect(work.githubURL(number: 18, isPull: true)?.absoluteString == "https://github.com/sample/app/pull/18")
    #expect(groups.first { $0.orchestrator.id == remote.id }?.boxes.count == 1)
    #expect(groups.first { $0.orchestrator.id == standalone.id }?.state == .ready)
    #expect(groups.first { $0.orchestrator.id == bad.id }?.githubURL(number: 10, isPull: true) == nil)
}

@MainActor @Test func taskPaneKeepsTerminalAndFilesScopedToChild() async throws {
    let host = ConnectionSession()
    await host.connect(client: DemoClient(), label: "Fixture", demo: true)
    defer { host.disconnect() }
    await host.selection.selectBox("demo-ui")
    let child = host.makeTaskSelection()
    try await host.commands.performBoxAction(.start, boxID: "demo-api", connection: host.connectionState.connectionID)
    await child.selectBox("demo-api")
    let exec = try #require(child.selectedExec)
    #expect(child.canAttachTerminal(exec))
    #expect(try child.fileAccess().box == "demo-api")
    #expect(host.selection.sandboxID == "demo-ui")
    #expect(try host.selection.fileAccess().box == "demo-ui")
}
