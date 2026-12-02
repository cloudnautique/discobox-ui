import Foundation
#if canImport(Darwin)
import Darwin
#else
import Glibc
#endif

public protocol DiscoboxClient: Sendable {
    func perform(_ request: BridgeRequest) async throws -> Data
    func prepareConnection() async throws -> String?
    func retireInterruptedTransport() async
    func closeConnection()
}

extension DiscoboxClient {
    public func prepareConnection() async throws -> String? { nil }
    public func retireInterruptedTransport() async {}
    public func closeConnection() {}
    public func decode<T: Decodable & Sendable>(_ request: BridgeRequest, as type: T.Type) async throws -> T {
        let data = try await perform(request)
        do { return try JSONDecoder().decode(type, from: data) }
        catch { throw DiscoboxError("The server returned an unexpected response: \(error.localizedDescription)") }
    }
}

/// A separate process for each bounded request keeps cancellation independent
/// from the backend. Each operation passes only its own permission flag.
public actor CompanionClient: DiscoboxClient {
    public nonisolated static func cancelAllRequests() { ProcessRequest.cancelAll() }
    let executable: URL
    private let endpoint: String
    private nonisolated let remote: IrohConnection?
    private let probeTimeout: TimeInterval
    private let approvalTimeout: TimeInterval

    public init(executable: URL, endpoint: String, identitySeed: Data? = nil, relayURLs: [String] = [], directOnly: Bool = false) {
        self.executable = executable
        self.endpoint = endpoint
        probeTimeout = 20
        approvalTimeout = 25
        remote = identitySeed.map { IrohConnection(executable: executable, endpoint: endpoint, seed: $0, relayURLs: relayURLs, directOnly: directOnly) }
    }
    // Short deadlines let offline tests exercise a truly unresponsive helper.
    init(executable: URL, endpoint: String, approvalTimeout: TimeInterval, probeTimeout: TimeInterval = 20) {
        self.probeTimeout = probeTimeout
        self.executable = executable; self.endpoint = endpoint
        self.approvalTimeout = approvalTimeout; remote = nil
    }
    public func prepareConnection() async throws -> String? {
        if let remote { return try await remote.prepare() }
        return endpoint
    }
    public func retireInterruptedTransport() async { await remote?.retireEstablished() }
    public nonisolated func closeConnection() { remote?.close() }

    public func perform(_ request: BridgeRequest) async throws -> Data {
        try await perform(request, progress: nil)
    }
    public func perform(_ request: BridgeRequest, progress: (@Sendable (Int64) -> Void)?) async throws -> Data {
        let destination = try await prepareConnection() ?? endpoint
        let payload = try JSONEncoder().encode(request)
        let isApproval = [.approvalContext, .approvals, .secrets, .answer, .createSecret].contains(request.operation)
        let writesApproval = [.answer, .createSecret].contains(request.operation)
        let timeoutMessage = writesApproval
            ? "The remote approval operation timed out. It may have been recorded. Reload the request and check stored credentials before trying again. Nothing was retried."
            : "Checking approvals timed out. The computer may be unreachable. Reload to try again; no decision was sent."
        let deadline: TimeInterval?
        let message: String
        switch request.operation {
        case .rotateToken:
            deadline = approvalTimeout
            message = "The server did not confirm token rotation in time. Check the credential before retrying."
        case .defaultProject, .sandboxes:
            deadline = probeTimeout
            message = "The computer did not respond to the connection check in time."
        case .serverPeer:
            deadline = 5
            message = "The computer did not report its identity in time."
        default:
            deadline = isApproval ? approvalTimeout : nil
            message = timeoutMessage
        }
        let job = ProcessRequest(executable: executable, endpoint: destination, timeout: deadline, timeoutMessage: message,
                                 permission: request.operation.permission, payload: payload, progress: progress)
        let context = GuestReadDiagnostics.context
        let token: UUID?
        if let context { token = try await context.metrics.begin(context.loop) { job.cancel() } }
        else { token = nil }
        let data: Data
        do {
            data = try await withTaskCancellationHandler {
                try Task.checkCancellation()
                return try await BlockingThread.run(name: "Discobox companion request") { try job.run() }
            } onCancel: { job.cancel() }
            try Task.checkCancellation()
            if let token { await context?.metrics.end(token, cancelled: false) }
        } catch {
            if let token { await context?.metrics.end(token, cancelled: error is CancellationError || Task.isCancelled) }
            throw error
        }
        let response: BridgeResponse
        do { response = try JSONDecoder().decode(BridgeResponse.self, from: data) }
        catch { throw DiscoboxError("The companion returned an invalid response. Rebuild the app and companion together.") }
        guard response.version == BridgeRequest.protocolVersion else { throw DiscoboxError("Unsupported companion protocol version. Rebuild the app and companion together.") }
        if let error = response.error, !error.isEmpty { throw DiscoboxError(error, kind: .init(wire: response.errorKind)) }
        guard (200..<300).contains(response.status) else {
            if response.status == 401 || response.status == 403 {
                throw DiscoboxError("Access refused (\(response.status)). For Iroh, enroll this app’s peer ID on the remote server or check whether it was revoked. Discobot authentication is not supported.", kind: .unauthorized)
            }
            let problem = response.body.flatMap { try? JSONDecoder().decode(APIProblem.self, from: $0) }
            let detail = problem?.detail ?? problem?.error ?? problem?.message ?? "The request was refused."
            throw DiscoboxError("HTTP \(response.status): \(detail)", kind: [408, 425, 429, 500, 502, 503, 504].contains(response.status) ? .transport : .other, httpStatus: response.status)
        }
        return response.body ?? Data()
    }
}

private struct BridgeResponse: Decodable {
    let version: Int
    let status: Int
    let body: Data?
    let error: String?
    let errorKind: String?
}
private struct APIProblem: Decodable {
    let detail: String?
    let error: String?
    let message: String?
}

/// Foundation's Process has blocking pipe I/O. `run()` executes on a
/// dedicated `BlockingThread`, never the cooperative pool; the lock protects
/// its launch/cancel race, not UI state.
private final class ProcessRequest: @unchecked Sendable {
    private final class Registry: @unchecked Sendable {
        let lock = NSLock()
        var jobs: [ObjectIdentifier: ProcessRequest] = [:]
    }
    private static let registry = Registry()
    static func cancelAll() {
        let jobs = registry.lock.withLock { Array(registry.jobs.values) }
        for job in jobs { job.cancel() }
    }
    private let lock = NSLock()
    private var cancelled = false
    private var timedOut = false
    private let timeout: TimeInterval?
    private let timeoutMessage: String
    private let process = Process()
    private let payload: Data
    private let progress: (@Sendable (Int64) -> Void)?

    init(executable: URL, endpoint: String, timeout: TimeInterval?, timeoutMessage: String, permission: BridgeRequest.Operation.Permission, payload: Data, progress: (@Sendable (Int64) -> Void)? = nil) {
        self.progress = progress
        self.timeout = timeout; self.timeoutMessage = timeoutMessage
        process.executableURL = executable
        if Task.currentPriority.rawValue <= TaskPriority.utility.rawValue { process.qualityOfService = .utility }
        let flag: [String] = switch permission {
        case .read: []
        case .manage: ["--allow-manage"]
        case .shell: ["--allow-shell"]
        }
        var environment = ProcessInfo.processInfo.environment
        environment["DISCOBOX_UI_READ_TRIGGER"] = GuestReadDiagnostics.scheduled ? "scheduled" : "requested"
        environment["DISCOBOX_UI_GENERATION"] = GuestReadDiagnostics.context?.generation.uuidString
        process.environment = environment
        process.arguments = ["--endpoint", endpoint] + flag
        self.payload = payload
    }

    func cancel() {
        lock.withLock {
            cancelled = true
            if process.isRunning { process.terminate() }
        }
    }

    private func expire() {
        lock.withLock {
            guard process.isRunning, !cancelled else { return }
            timedOut = true
            process.terminate()
        }
        // A stuck helper can also ignore SIGTERM. Kill only this request's
        // child, never the shared Iroh transport or the remote server.
        DispatchQueue.global().asyncAfter(deadline: .now() + 0.5) { [weak self] in
            guard let self else { return }
            self.lock.withLock {
                if self.timedOut && self.process.isRunning { _ = kill(self.process.processIdentifier, SIGKILL) }
            }
        }
    }

    func run() throws -> Data {
        Self.registry.lock.withLock { Self.registry.jobs[ObjectIdentifier(self)] = self }
        defer { _ = Self.registry.lock.withLock { Self.registry.jobs.removeValue(forKey: ObjectIdentifier(self)) } }
        let stdin = Pipe()
        let stdout = Pipe()
        process.standardInput = stdin
        process.standardOutput = stdout
        let progressPipe = Pipe()
        if let progress {
            let lines = ProgressLines(receive: progress)
            progressPipe.fileHandleForReading.readabilityHandler = { handle in
                let data = handle.availableData
                if data.isEmpty { handle.readabilityHandler = nil; return }
                lines.append(data)
            }
            process.standardError = progressPipe
        } else { process.standardError = FileHandle.nullDevice }
        defer { progressPipe.fileHandleForReading.readabilityHandler = nil; try? progressPipe.fileHandleForReading.close(); try? progressPipe.fileHandleForWriting.close() }
        defer {
            try? stdin.fileHandleForWriting.close()
            try? stdout.fileHandleForReading.close()
        }
        try lock.withLock {
            if cancelled { throw CancellationError() }
            do { try process.run() }
            catch { throw DiscoboxError("Could not launch the companion. Build the app with scripts/build-app.sh. \(error.localizedDescription)") }
        }
        let deadline = DispatchWorkItem { [weak self] in self?.expire() }
        if let timeout { DispatchQueue.global().asyncAfter(deadline: .now() + timeout, execute: deadline) }
        defer { deadline.cancel() }
        do {
            try stdin.fileHandleForWriting.write(contentsOf: payload)
            try stdin.fileHandleForWriting.close()
            var output = Data()
            while let chunk = try stdout.fileHandleForReading.read(upToCount: 64 * 1024), !chunk.isEmpty {
                output.append(chunk)
                guard output.count <= 12 * 1024 * 1024 else {
                    cancel()
                    throw DiscoboxError("Companion response exceeded the size limit.")
                }
            }
            process.waitUntilExit()
            if lock.withLock({ timedOut }) { throw DiscoboxError(timeoutMessage, connectionRetryable: true) }
            if lock.withLock({ cancelled }) { throw CancellationError() }
            guard process.terminationStatus == 0 else { throw DiscoboxError("The companion exited unexpectedly (\(process.terminationStatus)).", connectionRetryable: true) }
            return output
        } catch {
            cancel()
            process.waitUntilExit()
            if lock.withLock({ timedOut }) { throw DiscoboxError(timeoutMessage, connectionRetryable: true) }
            throw error
        }
    }
}

private final class ProgressLines: @unchecked Sendable {
    private let lock = NSLock()
    private var pending = Data()
    private let receive: @Sendable (Int64) -> Void
    init(receive: @escaping @Sendable (Int64) -> Void) { self.receive = receive }
    func append(_ data: Data) {
        let values: [Int64] = lock.withLock {
            pending.append(data)
            var values: [Int64] = []
            while let end = pending.firstIndex(of: 10) {
                if let text = String(data: pending[..<end], encoding: .utf8), let value = Int64(text) { values.append(value) }
                pending.removeSubrange(...end)
            }
            if pending.count > 1024 { pending.removeAll() }
            return values
        }
        for value in values { receive(value) }
    }
}
