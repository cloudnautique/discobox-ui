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
    #expect(lead.statusSource.id == verify.id)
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

private actor TaskServiceFixture: DiscoboxClient {
    let demo = DemoClient()
    private(set) var serviceTargets: [String] = []
    func perform(_ request: BridgeRequest) async throws -> Data {
        if request.operation == .services, let id = request.sandboxID { serviceTargets.append(id) }
        return try await demo.perform(request)
    }
}

@MainActor @Test func taskPaneKeepsTerminalFilesAndServicesScopedToChild() async throws {
    let host = ConnectionSession()
    let client = TaskServiceFixture()
    await host.connect(client: client, label: "Fixture", demo: true)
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
    let requests = await client.serviceTargets
    let demand = UUID()
    child.showServices(for: "demo-api", token: demand)
    await child.refreshVisibleServices()
    #expect(await client.serviceTargets == requests + ["demo-api"])
    #expect(child.services.contains { $0.ports?.contains(5173) == true })
    child.hideServices(demand)
    await child.refreshVisibleServices(force: true)
    #expect(await client.serviceTargets == requests + ["demo-api"])
}

@Test func workInboxDistinguishesPowerActivityAndStaleReports() throws {
    func item(_ display: String, program: String? = nil, current: Bool = true) throws -> ConnectedBox {
        var runtime: [String: Any] = ["state": "ready", "displayState": display]
        if let program {
            runtime["agentStatus"] = ["sessions": [["primary": true, "programStatus": ["state": program]]]]
        }
        let data: [String: Any] = ["id": "box", "projectId": "p", "displayName": "Box", "config": [:], "runtime": runtime]
        let box = try JSONDecoder().decode(Sandbox.self, from: JSONSerialization.data(withJSONObject: data))
        return .init(location: .init(connection: "local", box: box.id), computer: "Local", box: box,
                     needsAttention: false, activity: AgentActivity(box: box), power: BoxPowerStatus(box: box, reachable: current))
    }
    #expect(try OrchestratorWork.state(of: item("running", program: "working")) == .working)
    #expect(try OrchestratorWork.state(of: item("running", program: "idle")) == .running)
    #expect(try OrchestratorWork.statusLabel(for: item("running", program: "idle")) == "Idle")
    #expect(try OrchestratorWork.state(of: item("running", program: "working", current: false)) == .unknown)
    #expect(try OrchestratorWork.state(of: item("stopped")) == .stopped)
    #expect(try OrchestratorWork.state(of: item("restarting")) == .transitioning)
    #expect(try OrchestratorWork.state(of: item("failed")) == .needsYou)
}
