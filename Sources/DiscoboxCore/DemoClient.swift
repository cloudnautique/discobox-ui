import Foundation

/// Self-contained fixture data. Demo never opens a socket or starts a process.
public actor DemoClient: DiscoboxClient {
    private var boxOverrides: [String: [String: Any]] = [:]
    private var purgedBoxes: Set<String> = []
    private var closedShells: Set<String> = []
    private var newBoxes: [[String: Any]] = []
    private var messages: [String] = []
    public private(set) var lastApprovalAction: String?
    private var additionalShells = 0
    public func setAdditionalShells(_ count: Int) { additionalShells = min(2, max(0, count)) }
    private var pendingRequests: Bool
    public init(pendingRequests: Bool = false) { self.pendingRequests = pendingRequests }

    public func setPendingRequests(_ pending: Bool) { pendingRequests = pending }

    public func perform(_ request: BridgeRequest) async throws -> Data {
        switch request.operation {
        case .rotateToken: throw DiscoboxError("Token rotation requires a connected computer.")
        case .credentialRoutes: throw DiscoboxError("Editing routes requires a connected computer.")
        case .boxLink: throw DiscoboxError("No box link parser in the demo fixture")
        case .serverPeer: return Data("{}".utf8)
        case .updateSecretLimits: return Data("{}".utf8)
        case .harnessDetails: return Data(#"{"harness":{"id":"demo-harness","name":"Demo agent","revision":2,"saveBack":{"version":1},"configuredFiles":[{"path":"~/.config/agent/settings.json","content":"{}"}]},"bindings":[{"bindingId":"login","secretId":"demo-login","secretName":"Agent subscription","envVar":"AGENT_TOKEN","use":true,"from":"harnessConfig"}],"secrets":[{"id":"demo-login","type":"oauth","name":"Agent subscription"}]}"#.utf8)
        case .harnessChanges: return Data(#"{"changes":{"candidateId":"demo-candidate","harnessConfigId":"demo-harness","state":"pending","configRevision":2,"files":[{"path":"~/.config/agent/settings.json","previous":{"content":"{}"},"file":{"content":"{\"theme\":\"dark\"}"}}],"credentials":[{"provider":"claude-code","envName":"AGENT_TOKEN","type":"oauth","account":"Demo subscription"}],"diagnostics":[]},"fingerprint":"fixture"}"#.utf8)
        case .saveHarnessChanges: return Data(#"{"candidateId":"demo-candidate","harnessConfigId":"demo-harness","configRevision":3,"state":"saved"}"#.utf8)
        case .discardHarnessChanges: return Data(#"{"candidateId":"demo-candidate","state":"discarded"}"#.utf8)
        case .poolConfiguration, .updatePoolProxy: return Data(#"{"id":"local","name":"Development","proxy":null,"outbound":{"mode":"direct","source":"server-default","restartRequired":false,"probes":{"server":{"https":{"state":"untested"}}}}}"#.utf8)
        case .poolResources:
            let gib = 1_073_741_824.0
            let report: [String: Any] = [
                "reportedAt": Date.ISO8601FormatStyle(includingFractionalSeconds: true).format(Date()),
                "cpu": ["vcpus": 0.2, "capacityVcpus": 8],
                "memory": ["currentBytes": gib, "capacityBytes": 16 * gib, "availableBytes": 10 * gib],
                "total": ["cpuVcpus": 1.4, "capacityVcpus": 8, "memoryBytes": 3 * gib, "capacityBytes": 16 * gib],
                "storage": ["filesystem": ["totalBytes": 100 * gib, "usedBytes": 40 * gib, "freeBytes": 55 * gib],
                            "walk": ["observedAt": Date().ISO8601Format(), "dataBytes": 8 * gib, "cacheBytes": 18 * gib, "buildBytes": 5 * gib]]
            ]
            return try JSONSerialization.data(withJSONObject: ["defaultPoolId": "local", "pools": [
                ["id": "local", "name": "Development", "platform": "linux/arm64", "ready": true, "schedulable": true, "resources": report],
                ["id": "remote", "name": "Experiments", "platform": "linux/arm64", "ready": false, "schedulable": true]
            ]])
        case .clearPoolCache:
            let list = try JSONSerialization.jsonObject(with: Data(Self.boxes.utf8)) as! [String: Any]
            let boxes = ((list["sandboxes"] as! [[String: Any]]) + newBoxes).map { boxOverrides[$0["id"] as! String] ?? $0 }
            var stopped: [String] = []
            for var box in boxes where box["poolId"] as? String == request.poolID {
                let runtime = box["runtime"] as? [String: Any]
                if runtime?["runtimeState"] as? String == "running" {
                    stopped.append(box["id"] as! String)
                    box["runtime"] = ["state": "ready", "runtimeState": "stopped"]
                    boxOverrides[box["id"] as! String] = box
                }
            }
            return try JSONSerialization.data(withJSONObject: ["stoppedSandboxIds": stopped])
        case .boxAction:
            let list = try JSONSerialization.jsonObject(with: Data(Self.boxes.utf8)) as! [String: Any]
            let all = (list["sandboxes"] as! [[String: Any]]) + newBoxes
            guard let id = request.sandboxID, var box = boxOverrides[id] ?? all.first(where: { $0["id"] as? String == id }) else { throw DiscoboxError("Box not found") }
            switch request.action {
            case "purge": purgedBoxes.insert(id)
            case "rename": box["displayName"] = request.name
            case "archive": box["runtime"] = ["state": "archived", "displayState": "archived"]
            case "stop", "unarchive": box["runtime"] = ["state": "ready", "runtimeState": "stopped"]
            default: box["runtime"] = ["state": "ready", "runtimeState": "running"]
            }
            boxOverrides[id] = box
            return Data("{}".utf8)
        case .usageHeaders: return Data(#"{"headers":{}}"#.utf8)
        case .usage:
            if request.usagePage?.host != "chatgpt.com" || request.usagePage?.after != nil {
                return try JSONSerialization.data(withJSONObject: ["records": [], "through": request.usagePage?.after ?? "", "full": false])
            }
            return try JSONSerialization.data(withJSONObject: ["records": [["id": "demo-quota", "poolId": "local", "sandboxId": "demo-ui", "createdAt": "2026-10-27T17:00:00Z", "provider": "codex"]], "through": "http_1", "full": false])
        case .auditBody where request.recordID == "demo-quota":
            return try JSONSerialization.data(withJSONObject: ["text": #"{"rate_limit":{"primary_window":{"used_percent":70,"limit_window_seconds":18000,"reset_at":1793124000},"secondary_window":{"used_percent":30,"limit_window_seconds":604800}}}"#, "truncated": false])
        case .auditBody, .saveAuditBody: return Data(#"{"text":"Offline response"}"#.utf8)
        case .files: return Data(#"{"path":"/workspace","entries":[]}"#.utf8)
        case .upload, .download: throw DiscoboxError("File transfer is unavailable in the offline demo.")
        case .tools: return Data(#"{"tools":[]}"#.utf8)
        case .openTool, .newAgent: throw DiscoboxError("Tool execution is unavailable in the offline demo.")
        case .approvalContext: return Data(#"{"secrets":[],"held":[],"bindings":[],"fingerprint":"demo"}"#.utf8)
        case .approvals:
            return Data((pendingRequests ? #"{"approvalRequests":[{"kind":"credential","credential":{"id":"demo-request","sandboxId":"demo-ui","status":"pending","name":"GitHub","hosts":["api.github.com"],"grantTTLSeconds":3600,"justification":"Read repository issues to investigate a reported bug.","policy":{"statements":[{"effect":"allow","actions":["read"],"resource":{"type":"issue"}}],"resolved":{"primary.repo":"example/project"}}}}]}"# : #"{"approvalRequests":[]}"#).utf8)
        case .secrets: return Data(#"{"secrets":[{"id":"demo-token","name":"GitHub token","host":"api.github.com","maxGrantTTLSeconds":28800}]}"#.utf8)
        case .answer: lastApprovalAction = request.action; pendingRequests = false; return Data("{}".utf8)
        case .deleteSecret: return Data("{}".utf8)
        case .createSecret: return Data(#"{"id":"demo-token"}"#.utf8)
        case .setDefaultHarness: throw DiscoboxError("Default harness editing is unavailable in the offline demo.")
        case .harnesses:
            return Data(#"{"harnessConfigs":[{"id":"demo-harness","name":"Demo agent","configured":true}]}"#.utf8)
        case .createBox:
            let list = try JSONSerialization.jsonObject(with: Data(Self.boxes.utf8)) as! [String: Any]
            var box = (list["sandboxes"] as! [[String: Any]])[0]
            box["id"] = "demo-" + UUID().uuidString
            box["displayName"] = "New demo box"
            box["poolId"] = request.poolID ?? "local"
            newBoxes.append(box)
            return try JSONSerialization.data(withJSONObject: box)
        case .closeShell, .closeTerminal:
            if let id = request.execID { closedShells.insert(id) }
            return Data("{}".utf8)
        case .audit:
            return Data(#"{"records":[{"id":"demo-hook","source":"Hooks","order":1,"time":"2026-10-26T14:00:00Z","summary":"Agent started a task","detail":"{\"event\": \"task.started\"}"},{"id":"demo-http","source":"HTTP","order":2,"time":"2026-10-26T14:00:01Z","summary":"GET 200 api.example.test","detail":"{\"method\": \"GET\", \"statusCode\": 200}"}],"missing":[],"limited":[]}"#.utf8)
        case .defaultProject:
            return Data(#"{"id":"demo","name":"Personal workspace","default":true}"#.utf8)
        case .sandboxes:
            var list = try JSONSerialization.jsonObject(with: Data(Self.boxes.utf8)) as! [String: Any]
            list["sandboxes"] = ((list["sandboxes"] as! [[String: Any]]) + newBoxes).filter { !purgedBoxes.contains($0["id"] as! String) }.map { item in
                var box = boxOverrides[item["id"] as! String] ?? item
                var runtime = box["runtime"] as! [String: Any]
                runtime["resources"] = ["observedAt": Date().ISO8601Format(), "cpu": ["vcpus": 1.2], "memory": ["currentBytes": 2_147_483_648.0, "residentBytes": 1_610_612_736.0], "processCount": 12, "storage": ["totalBytes": 4_294_967_296.0, "sourcesBytes": 3_221_225_472.0], "processes": [["pid": 42, "command": "agent", "vcpus": 1.1, "residentBytes": 1_073_741_824.0]]]
                box["runtime"] = runtime
                return box
            }
            return try JSONSerialization.data(withJSONObject: list)
        case .execs:
            let runtime = boxOverrides[request.sandboxID ?? ""]?["runtime"] as? [String: Any]
            let stopped = runtime.map { $0["runtimeState"] as? String != "running" } ?? (request.sandboxID == "demo-api")
            var rows: [[String: Any]] = [
                ["id":"agent-1", "status": stopped ? "exited" : "running", "command":["bash"],
                 "startupCommand":["claude"], "workdir":"/workspace/discobox", "tty":true, "primary":true],
                ["id":"shell-1", "status":stopped ? "exited" : "running", "command":["bash"],
                 "workdir":"/workspace/discobox", "tty":true]
            ]
            for index in 0..<additionalShells {
                rows.append(["id": "shell-extra-" + String(index + 1), "status": stopped ? "exited" : "running", "command": ["bash"], "workdir": "/workspace/discobox", "tty": true])
            }
            return try JSONSerialization.data(withJSONObject: ["execs": rows.filter { !closedShells.contains($0["id"] as! String) }])
        case .services:
            return Data(#"{"services":[{"id":"web","name":"Development server","description":"Vite preview","status":"running","ports":[5173]},{"id":"api","name":"API","description":"Local application API","status":"running","ports":[8080]}]}"#.utf8)
        case .screen:
            let lines = request.execID?.hasPrefix("shell-") == true
                ? ["discobox /workspace/discobox", "", "$ git status", "On branch feature/native-workspace", "nothing to commit, working tree clean", "", "$ "]
                : ["╭─ Claude Code ───────────────────────────────────────╮", "│ /workspace/discobox                                │", "╰────────────────────────────────────────────────────╯", "", "❯ Build a native workspace for our existing boxes.", "", "● I’ve reviewed the API and the client boundaries.", "  Existing boxes remain available from every client.", "", "  ✓ Project and box navigation", "  ✓ Services and terminal inspection", "  ✓ Read-only by default", "", "Ready for your next message.", ""]
            return try JSONSerialization.data(withJSONObject: [
                "rows":24, "cols":100, "lines":lines + messages, "scrollback":[],
                "title":"Native workspace", "exited": request.sandboxID == "demo-api"
            ])
        case .newShell:
            closedShells.remove("shell-1")
            return Data(#"{"id":"shell-1","status":"running","command":["bash"],"workdir":"/workspace/discobox","tty":true}"#.utf8)

        }
    }

    private static let boxes = #"""
    {"sandboxes":[
      {"id":"demo-ui","projectId":"demo","displayName":"Native macOS workspace","config":{"name":"discobox-ui","model":"claude-sonnet","harnessConfigId":"demo-harness"},"runtime":{"state":"ready","runtimeState":"running"},"meta":{"description":"A focused desktop experience for your coding agents.","tags":{"repository":"discobox-ui","branch":"feature/native-workspace"}},"poolId":"local","platform":"linux/arm64"},
      {"id":"demo-api","projectId":"demo","parentSandboxId":"demo-ui","displayName":"Review API pagination","config":{"name":"discobox"},"runtime":{"state":"ready","runtimeState":"stopped"},"meta":{"description":"Inspect the last terminal screen without waking the box.","tags":{"repository":"discobox"}},"poolId":"local","platform":"linux/arm64"},
      {"id":"demo-tests","projectId":"demo","displayName":"Investigate integration tests","config":{"name":"discobox"},"runtime":{"state":"failed","errorMessage":"Source delivery needs attention."},"meta":{"tags":{"repository":"discobox"}},"poolId":"remote"}
    ]}
    """#
}
