import AppKit
import SwiftUI
import GhosttyKit
import DiscoboxCore

/// One runtime for the process; surfaces and their PTY children belong to the
/// session store, rather than to transient SwiftUI view values.
@MainActor final class GhosttyRuntime {
    static let shared = GhosttyRuntime()
    private(set) var app: ghostty_app_t?
    private(set) var error: String?

    private init() {
        let resources = ProcessInfo.processInfo.environment["GHOSTTY_RESOURCES_DIR"] ?? Bundle.main.resourceURL!.appendingPathComponent("ghostty").path
        setenv("GHOSTTY_RESOURCES_DIR", resources, 1)
        guard ghostty_init(0, nil) == 0, let config = ghostty_config_new() else {
            error = "Ghostty could not initialize. Rebuild the app bundle."; return
        }
        defer { ghostty_config_free(config) }
        // Use embedding defaults, not the user's standalone Ghostty commands.
        ghostty_config_finalize(config)
        var runtime = ghostty_runtime_config_s()
        runtime.wakeup_cb = { _ in
            DispatchQueue.main.async { if let app = GhosttyRuntime.shared.app { ghostty_app_tick(app) } }
        }
        runtime.action_cb = { _, target, action in
            MainActor.assumeIsolated {
                guard target.tag == GHOSTTY_TARGET_SURFACE,
                      let surface = target.target.surface,
                      let userdata = ghostty_surface_userdata(surface) else { return false }
                let view = Unmanaged<GhosttyTerminalView>.fromOpaque(userdata).takeUnretainedValue()
                if action.tag == GHOSTTY_ACTION_SHOW_CHILD_EXITED {
                    // Keep the last remote screen intact; native chrome owns
                    // disconnection instead of a "press any key to close" prompt.
                    view.processEnded()
                    return true
                }
                if action.tag == GHOSTTY_ACTION_OPEN_URL, let handler = view.openURL,
                   let pointer = action.action.open_url.url {
                    let data = Data(bytes: pointer, count: Int(action.action.open_url.len))
                    guard let raw = String(data: data, encoding: .utf8) else { return false }
                    return handler(raw)
                }
                if action.tag == GHOSTTY_ACTION_RENDERER_HEALTH {
                    if action.action.renderer_health == GHOSTTY_RENDERER_HEALTH_UNHEALTHY {
                        view.failed?("Ghostty reported a rendering failure. Reconnect this terminal.")
                    }
                    return true
                }
                return false
            }
        }
        runtime.read_clipboard_cb = { userdata, _, state in
            MainActor.assumeIsolated {
                guard let userdata else { return }
                let view = Unmanaged<GhosttyTerminalView>.fromOpaque(userdata).takeUnretainedValue()
                guard !view.readOnly, let surface = view.surface else { return }
                let text = NSPasteboard.general.string(forType: .string) ?? ""
                text.withCString { ghostty_surface_complete_clipboard_request(surface, $0, state, false) }
            }
        }
        // Clipboard confirmations return to Ghostty before asking. The text is
        // copied now because Ghostty owns it only for this call. The surface
        // can be freed while the sheet is open, so the answer completes the
        // request only if the same view still owns that same live surface.
        runtime.confirm_read_clipboard_cb = { userdata, text, state, kind in
            MainActor.assumeIsolated {
                guard let userdata, let text else { return }
                let view = Unmanaged<GhosttyTerminalView>.fromOpaque(userdata).takeUnretainedValue()
                guard !view.readOnly, let surface = view.surface else { return }
                let content = String(cString: text)
                StudioAppKitDialog.confirm(title: kind == GHOSTTY_CLIPBOARD_REQUEST_PASTE ? "Paste into terminal?" : "Allow terminal clipboard access?",
                    symbol: "doc.on.clipboard", message: "The terminal requested clipboard content. Pasting multiple lines can execute commands.", confirmTitle: "Allow",
                    for: view.window) { [weak view] accepted in
                    guard accepted, let view, !view.readOnly, view.surface == surface else { return }
                    content.withCString { ghostty_surface_complete_clipboard_request(surface, $0, state, true) }
                }
            }
        }
        runtime.write_clipboard_cb = { userdata, text, _, confirm in
            MainActor.assumeIsolated {
                guard let text else { return }
                let content = String(cString: text)
                guard confirm else { GhosttyRuntime.writeClipboard(content); return }
                let window = userdata.map { Unmanaged<GhosttyTerminalView>.fromOpaque($0).takeUnretainedValue() }?.window
                StudioAppKitDialog.confirm(title: "Allow terminal to replace the clipboard?", symbol: "doc.on.clipboard",
                    message: "The terminal requested permission to replace your Mac’s clipboard.", confirmTitle: "Allow",
                    for: window) { accepted in
                    if accepted { GhosttyRuntime.writeClipboard(content) }
                }
            }
        }
        runtime.close_surface_cb = { userdata, _ in
            MainActor.assumeIsolated {
                guard let userdata else { return }
                Unmanaged<GhosttyTerminalView>.fromOpaque(userdata).takeUnretainedValue().ended?()
            }
        }
        app = ghostty_app_new(&runtime, config)
        if app == nil { error = "Ghostty could not create its renderer." }
        NotificationCenter.default.addObserver(self, selector: #selector(focusChanged), name: NSApplication.didBecomeActiveNotification, object: nil)
        NotificationCenter.default.addObserver(self, selector: #selector(focusChanged), name: NSApplication.didResignActiveNotification, object: nil)
    }
    @objc private func focusChanged() { if let app { ghostty_app_set_focus(app, NSApp.isActive) } }
    private static func writeClipboard(_ text: String) {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
    }
}

struct TerminalIdentity: Hashable {
    let connection: UUID
    let endpoint: String
    let project: String
    let box: String
    let exec: String
    let demo: Bool
}

@MainActor @Observable final class TerminalSession {
    let view: GhosttyTerminalView
    var ended = false
    var error: String?
    var connectionState = "connecting"
    var connectionMessage: String?
    var canReconnect: Bool {
        ended || error != nil || ["reconnecting", "disconnected", "ended", "output-stalled"].contains(connectionState)
    }
    let previousOutput: String?
    private(set) var hasConnected = false
    private let status: TerminalAttachStatus?
    private var closed = false
    convenience init(identity: TerminalIdentity, previousOutput: String? = nil) {
        let status = identity.demo ? nil : try? TerminalAttachStatus()
        var args = identity.demo ? ["--terminal-demo"] : ["--attach", "--endpoint", identity.endpoint, "--project", identity.project, "--box", identity.box, "--exec", identity.exec, "--diagnostic-connection", identity.connection.uuidString]
        if !identity.demo && GuestReadDiagnostics.recoveryDisabled { args.append("--no-auto-reconnect") }
        if let status { args += ["--attach-status", status.path] }
        self.init(arguments: args, status: status, previousOutput: previousOutput)
        if identity.demo { connectionState = "connected"; hasConnected = true }
    }
    init(arguments: [String], status: TerminalAttachStatus? = nil, previousOutput: String? = nil) {
        self.status = status
        self.previousOutput = previousOutput
        view = GhosttyTerminalView(frame: NSRect(x: 0, y: 0, width: 800, height: 500))
        view.attachStatus = status
        view.ended = { [weak self] in self?.ended = true; self?.view.readOnly = true }
        view.failed = { [weak self] message in self?.error = message }
        status?.receive = { [weak self] state, message in
            guard let self, !self.closed else { return }
            self.connectionState = state
            self.connectionMessage = message
            self.view.readOnly = self.ended || ["connecting", "reconnecting", "disconnected", "ended", "output-stalled"].contains(state)
            if state == "connected" || state == "reconnected" { self.hasConnected = true }
        }
        // Ghostty executes command through a shell. Quote every argument,
        // including the bundled path; endpoint text must never become shell code.
        let command = ([CompanionLocation.executable.path] + arguments).map(Self.quote).joined(separator: " ")
        // Child exit needs no polling: Ghostty performs SHOW_CHILD_EXITED for
        // every exit (action_cb -> processEnded -> ended), and close_surface_cb
        // also reaches `ended`. Both arrive while the surface is hidden.
        error = view.start(command: command)
    }
    static func quote(_ value: String) -> String { "'" + value.replacingOccurrences(of: "'", with: "'\\''") + "'" }
    func close() { closed = true; status?.close(); view.close() }
}

@MainActor @Observable final class TerminalStore {
    /// Hidden sessions kept warm per computer. Each holds a Ghostty renderer,
    /// IO threads and scrollback plus an attach helper, stream and status FIFO.
    /// Eight covers the agent and shells of the last few boxes visited; older
    /// hidden ones are released and reattach (replaying the screen) on return.
    nonisolated static let defaultHiddenSessionLimit = 8
    /// Saved screens of released sessions, across identities. Each screen is
    /// capped at 8 MB by `outputText`, so at least four worst-case screens fit.
    nonisolated static let previousOutputBudget = 32 * 1024 * 1024
    private let hiddenSessionLimit: Int
    private var sessions: [TerminalIdentity: TerminalSession] = [:]
    private var recoveryAfter: [TerminalIdentity: Date] = [:]
    @ObservationIgnored private var previousOutput = BoundedTextStore<TerminalIdentity>(budget: TerminalStore.previousOutputBudget)
    @ObservationIgnored private var recency = RecencyList<TerminalIdentity>()
    /// Mounted LiveTerminal views per identity; see `present`.
    @ObservationIgnored private var presented: [TerminalIdentity: Int] = [:]
    @ObservationIgnored private var pendingRelease: Task<Void, Never>?
    init(hiddenSessionLimit: Int = TerminalStore.defaultHiddenSessionLimit) { self.hiddenSessionLimit = hiddenSessionLimit }

    /// The retained session, if any. Never starts a child, so `body` uses this.
    func existing(_ identity: TerminalIdentity) -> TerminalSession? { sessions[identity] }
    /// Returns the identity's session, starting its attach child if none is
    /// retained. Call from explicit actions (a view task), never from `body`.
    func session(_ identity: TerminalIdentity) -> TerminalSession {
        recency.touch(identity)
        if let value = sessions[identity] { return value }
        let value = TerminalSession(identity: identity, previousOutput: previousOutput.removeValue(forKey: identity)); sessions[identity] = value
        scheduleRelease()
        return value
    }
    /// Keeps `identity` presented while the calling view task runs; cancelling
    /// the task (the view disappearing or changing identity) hides it again.
    func present(_ identity: TerminalIdentity) async {
        presented[identity, default: 0] += 1
        if sessions[identity] != nil { recency.touch(identity) }
        while !Task.isCancelled { try? await Task.sleep(for: .seconds(3600)) }
        if let count = presented[identity], count > 1 { presented[identity] = count - 1 } else { presented.removeValue(forKey: identity) }
        if sessions[identity] != nil { recency.touch(identity) }
        scheduleRelease()
    }
    /// Views appear and disappear in separate tasks, in either order. Waiting
    /// a moment lets a box switch settle so a session about to be shown again
    /// is never released in between.
    private func scheduleRelease() {
        guard pendingRelease == nil else { return }
        pendingRelease = Task { [weak self] in
            do { try await Task.sleep(for: .seconds(1)) } catch { return }
            guard let self else { return }
            self.pendingRelease = nil
            self.releaseHiddenSessions()
        }
    }
    /// Releases least-recently-used hidden sessions beyond the limit exactly as
    /// Reconnect does: the screen is saved as previous output and the stream
    /// detaches. Presented, focused or mounted sessions are never released.
    func releaseHiddenSessions() {
        let hidden = recency.overflow(limit: hiddenSessionLimit) { identity in
            guard let session = sessions[identity] else { return false }
            return presented[identity] == nil && session.view.window == nil
        }
        for identity in hidden { retire(identity) }
    }
    func focus(_ identity: TerminalIdentity) {
        guard let view = sessions[identity]?.view else { return }
        DispatchQueue.main.async { [weak view] in
            guard let view, let window = view.window, window.isKeyWindow else { return }
            window.makeFirstResponder(view)
        }
    }
    func reconnect(_ identity: TerminalIdentity, session: TerminalSession) {
        guard sessions[identity] === session, session.canReconnect else { return }
        release(identity)
    }
    func release(_ identity: TerminalIdentity) {
        recoveryAfter.removeValue(forKey: identity)
        retire(identity)
    }
    private func retire(_ identity: TerminalIdentity) {
        recency.remove(identity)
        guard let old = sessions.removeValue(forKey: identity) else { return }
        // Failed connection attempts must not overwrite the last useful screen.
        let current = old.view.outputText()
        previousOutput.set(old.hasConnected && !current.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? current : old.previousOutput ?? current, for: identity)
        old.close()
    }
    private var identities: Set<TerminalIdentity> { Set(sessions.keys).union(previousOutput.keys).union(recoveryAfter.keys) }
    private func forget(_ identity: TerminalIdentity) {
        recoveryAfter.removeValue(forKey: identity)
        previousOutput.removeValue(forKey: identity)
        recency.remove(identity)
        sessions.removeValue(forKey: identity)?.close()
    }
    /// Reattach only an ended stream whose concrete exec was just confirmed
    /// live. No process is created in the box and no terminal input is replayed.
    func recoverInterrupted(_ inventory: BoxSelectionStore.TerminalInventory, connection: UUID) {
        guard !GuestReadDiagnostics.recoveryDisabled else { return }
        let now = Date()
        recoveryAfter = recoveryAfter.filter { $0.value > now }
        for identity in Array(sessions.keys) where identity.connection == connection && identity.project == inventory.project && identity.box == inventory.box && inventory.execIDs.contains(identity.exec) {
            guard let session = sessions[identity], session.ended, session.error == nil, session.connectionState != "output-stalled",
                  recoveryAfter[identity].map({ $0 <= now }) ?? true else { continue }
            recoveryAfter[identity] = now.addingTimeInterval(10)
            retire(identity)
        }
    }
    func closeTransport(_ endpoint: String) {
        for identity in identities where identity.endpoint == endpoint { forget(identity) }
    }
    func closeBox(_ box: String, connection: UUID) {
        for identity in identities where identity.box == box && identity.connection == connection { forget(identity) }
    }
    func retainExecs(_ inventory: BoxSelectionStore.TerminalInventory, connection: UUID) {
        for identity in identities where identity.connection == connection && identity.project == inventory.project && identity.box == inventory.box && !inventory.execIDs.contains(identity.exec) { forget(identity) }
    }
    func retainRunningBoxes(_ boxes: [Sandbox], connection: UUID) {
        let running = Set(boxes.filter(\.isRunning).map(\.id))
        for identity in identities where identity.connection == connection && !running.contains(identity.box) { forget(identity) }
    }
    func closeAll() {
        for session in sessions.values { session.close() }
        sessions.removeAll(); recoveryAfter.removeAll(); previousOutput.removeAll(); recency.removeAll()
        pendingRelease?.cancel(); pendingRelease = nil
    }
}

struct LiveTerminal: View {
    let identity: TerminalIdentity
    var focused = true
    var onFocus: (() -> Void)?
    @Environment(TerminalStore.self) private var store
    @Environment(ServiceForwards.self) private var forwards
    @Environment(ConnectionSession.self) private var workspace
    @Environment(Connections.self) private var connections: Connections?
    @Environment(WorkspaceCommands.self) private var commands: WorkspaceCommands?
    @Environment(BoxLinkNavigation.self) private var boxLinks: BoxLinkNavigation?
    @Environment(\.agentFocusHandoff) private var agentHandoff
    @State private var showingPreviousOutput = false
    var body: some View {
        // A single container keeps the presence task alive while the content
        // switches between the placeholder and the session.
        ZStack {
            if let session = store.existing(identity) { content(session) }
            else {
                // Starting the attach child is an explicit action, not a side
                // effect of evaluating body. It also replaces a session that
                // Reconnect or recovery retired while this view is shown.
                Color.clear.frame(maxWidth: .infinity, maxHeight: .infinity)
                    .contentShape(Rectangle()).onTapGesture {
                        if let agentHandoff {
                            agentHandoff.layout.agentFocused = true
                            commands?.requestAgentFocus(in: agentHandoff.layout)
                        }
                    }
                    .task(id: identity) { _ = store.session(identity) }
            }
        }
        .task(id: identity) { await store.present(identity) }
    }
    @ViewBuilder private func content(_ session: TerminalSession) -> some View {
        VStack(spacing: 0) {
            if let error = session.error { Notice(text: error, symbol: "exclamationmark.triangle") }
            TerminalSurface(view: session.view, focused: focused, onFocus: onFocus).id(identity)
            if session.canReconnect || session.connectionState == "connecting" {
                HStack(spacing: 12) {
                    VStack(alignment: .leading, spacing: 3) {
                        if session.ended || session.error != nil || ["disconnected", "ended"].contains(session.connectionState) { Label("Terminal disconnected · output is read-only", systemImage: "exclamationmark.triangle") }
                        else if session.connectionState == "output-stalled" { Label("Terminal output stalled · output is read-only", systemImage: "pause.circle") }
                        else { HStack { ProgressView().controlSize(.mini); Text(session.connectionState == "connecting" ? "Connecting terminal…" : "Reconnecting terminal…") } }
                        if let message = session.connectionMessage { Text(message).foregroundStyle(.secondary).lineLimit(2).textSelection(.enabled) }
                    }
                    Spacer()
                    Button("Copy Text") { session.view.copyOutput() }
                    if session.previousOutput != nil { Button("Previous Output…") { showingPreviousOutput = true } }
                    if session.canReconnect { Button("Reconnect now") { store.reconnect(identity, session: session) } }
                }.font(.caption).padding(8)
            } else if session.previousOutput != nil {
                HStack { Spacer(); Button("Previous Output…") { showingPreviousOutput = true } }.font(.caption).padding(6)
            }
        }
        .sheet(isPresented: $showingPreviousOutput) {
            StudioConfirmation(title: "Previous terminal output", symbol: "clock", subtitle: "Saved locally before reconnecting", width: 760) {
                TerminalTextView(text: session.previousOutput ?? "").frame(height: 440).studioCard()
            } footer: {
                HStack { Spacer(); Button("Done") { showingPreviousOutput = false }.keyboardShortcut(.cancelAction) }
            }
        }
        .onChange(of: ObjectIdentifier(session), initial: true) { _, _ in
            session.view.openURL = { [identity, weak workspace = workspace, weak forwards = forwards, weak view = session.view] raw in
                if BoxLinks.claims(raw) {
                    guard let workspace, workspace.connectionState.connectionID == identity.connection,
                          view?.window != nil, workspace.inventory.sandboxes.contains(where: { $0.id == identity.box }),
                          let connections, let commands, let boxLinks else { return true }
                    boxLinks.open(raw, reader: workspace, connections: connections, commands: commands)
                    return true
                }
                guard let workspace, let forwards, let url = URL(string: raw),
                      ["http", "https"].contains(url.scheme?.lowercased() ?? "") else { return false }
                forwards.openTerminalURL(url, identity: identity, workspace: workspace, window: view?.window)
                return true
            }
        }
    }
}

struct TerminalSurface: NSViewRepresentable {
    let view: GhosttyTerminalView
    let focused: Bool
    let onFocus: (() -> Void)?
    @Environment(\.agentFocusHandoff) private var handoff
    func makeNSView(context: Context) -> TerminalContainerView { TerminalContainerView() }
    func updateNSView(_ container: TerminalContainerView, context: Context) {
        view.onFocus = onFocus
        container.setFocusRequest(focused, handoff: handoff)
        container.bind(view)
    }
    static func dismantleNSView(_ container: TerminalContainerView, coordinator: ()) {
        // TerminalStore owns the surface. SwiftUI may cache and reuse this
        // native container when returning to a host/tab without another update.
        // Leave its child attached; updateNSView reparents it when needed, and
        // AppKit detaches it naturally when the container is deallocated.
    }
}

@MainActor final class TerminalContainerView: NSView {
    private var wantsFocus = false
    private var needsFocus = false
    private var focusScheduled = false
    private var handoff: AgentFocusRequest?
    func setFocusRequest(_ focused: Bool, handoff: AgentFocusRequest?) {
        if focused != wantsFocus || self.handoff !== handoff { needsFocus = focused }
        wantsFocus = focused
        self.handoff = handoff
    }

    // AppKit can attach a zero-sized container or restore the sidebar responder
    // while a sheet is closing. Layout and window notifications retry the same
    // request, and ordinary redraws do nothing after it has been fulfilled.
    @objc private func scheduleFocus() {
        guard needsFocus, !focusScheduled, handoff?.pending != false,
              let terminal, terminal.superview === self, window != nil else { return }
        focusScheduled = true
        DispatchQueue.main.async { [weak self] in
            guard let self else { return }
            self.focusScheduled = false
            guard self.needsFocus, self.handoff?.pending != false, let window = self.window,
                  window.isKeyWindow, window.attachedSheet == nil, !self.isHiddenOrHasHiddenAncestor,
                  let terminal = self.terminal, terminal.superview === self, terminal.presentationContainer === self,
                  self.bounds.width > 0, self.bounds.height > 0 else { return }
            if window.firstResponder === terminal || window.makeFirstResponder(terminal) {
                self.needsFocus = false
                self.handoff?.pending = false
            }
        }
    }
    private var terminal: GhosttyTerminalView?
    func bind(_ view: GhosttyTerminalView) {
        let changed = terminal !== view
        terminal = view
        // SwiftUI also updates outgoing, already-detached representables.
        // They must never steal a retained surface from the visible host.
        if window != nil && (changed || view.presentationContainer?.window == nil) { view.presentationContainer = self }
        mount()
    }
    private func mount() {
        guard window != nil, bounds.width > 0, bounds.height > 0, let terminal,
              terminal.presentationContainer === self else { return }
        defer { scheduleFocus() }
        if terminal.superview === self {
            // A cached representable can return with a child sized for the
            // previous pane. Autoresizing only applies subsequent size deltas.
            if terminal.frame != bounds { terminal.frame = bounds }
            return
        }
        for child in subviews { child.removeFromSuperview() }
        terminal.removeFromSuperview()
        terminal.frame = bounds
        terminal.autoresizingMask = [.width, .height]
        addSubview(terminal)
        terminal.refreshPresentation()
    }
    override func layout() {
        super.layout()
        if window != nil, terminal?.presentationContainer?.window == nil { terminal?.presentationContainer = self }
        mount()
    }
    override func viewWillMove(toWindow newWindow: NSWindow?) {
        if let window {
            NotificationCenter.default.removeObserver(self, name: NSWindow.didEndSheetNotification, object: window)
            NotificationCenter.default.removeObserver(self, name: NSWindow.didBecomeKeyNotification, object: window)
        }
        super.viewWillMove(toWindow: newWindow)
    }
    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        guard let window else {
            if terminal?.presentationContainer === self { terminal?.presentationContainer = nil }
            return
        }
        for name in [NSWindow.didEndSheetNotification, NSWindow.didBecomeKeyNotification] {
            NotificationCenter.default.addObserver(self, selector: #selector(scheduleFocus), name: name, object: window)
        }
        terminal?.presentationContainer = self
        needsFocus = wantsFocus
        mount()
    }
}

@MainActor final class GhosttyTerminalView: NSView, @preconcurrency NSTextInputClient, NSUserInterfaceValidations {
    fileprivate weak var presentationContainer: TerminalContainerView?
    weak var attachStatus: TerminalAttachStatus?
    private(set) var surface: ghostty_surface_t?
    var ended: (() -> Void)?
    var onFocus: (() -> Void)?
    var failed: ((String) -> Void)?
    var openURL: ((String) -> Bool)?
    var readOnly = false
    private var marked = NSAttributedString(string: "")
    private var inputText: [String]?
    private var markedSelection = NSRange(location: NSNotFound, length: 0)
    override var acceptsFirstResponder: Bool { true }
    override var isFlipped: Bool { true }

    func processEnded() { readOnly = true; ended?() }

    /// Read Ghostty's retained text directly; never needs a working backend.
    func outputText() -> String {
        guard let surface else { return "" }
        var selection = ghostty_selection_s()
        selection.top_left.tag = GHOSTTY_POINT_SCREEN
        selection.top_left.coord = GHOSTTY_POINT_COORD_TOP_LEFT
        selection.bottom_right.tag = GHOSTTY_POINT_SCREEN
        selection.bottom_right.coord = GHOSTTY_POINT_COORD_BOTTOM_RIGHT
        var result = ghostty_text_s()
        guard ghostty_surface_read_text(surface, selection, &result) else { return "" }
        defer { ghostty_surface_free_text(surface, &result) }
        guard let text = result.text else { return "" }
        let count = min(Int(result.text_len), 8 * 1024 * 1024)
        let bytes = UnsafeRawPointer(text).assumingMemoryBound(to: UInt8.self).advanced(by: Int(result.text_len) - count)
        return String(decoding: UnsafeBufferPointer(start: bytes, count: count), as: UTF8.self)
    }
    func copyOutput(to pasteboard: NSPasteboard = .general) {
        let text = outputText()
        guard !text.isEmpty else { return }
        pasteboard.clearContents(); pasteboard.setString(text, forType: .string)
    }

    func start(command: String) -> String? {
        let runtime = GhosttyRuntime.shared
        guard let app = runtime.app else { return runtime.error }
        wantsLayer = true
        var config = ghostty_surface_config_new()
        config.platform_tag = GHOSTTY_PLATFORM_MACOS
        config.platform.macos.nsview = Unmanaged.passUnretained(self).toOpaque()
        config.userdata = Unmanaged.passUnretained(self).toOpaque()
        config.scale_factor = Double(NSScreen.main?.backingScaleFactor ?? 2)
        config.font_size = 13
        config.wait_after_command = true
        // No local shell integration: the child exclusively transports remote bytes.
        surface = command.withCString { command in
            config.command = command
            return ghostty_surface_new(app, &config)
        }
        guard surface != nil else { return "Could not create the Ghostty terminal surface." }
        resizeSurface()
        return nil
    }
    func close() {
        if let surface { ghostty_surface_free(surface); self.surface = nil }
    }
    override func setFrameSize(_ newSize: NSSize) { super.setFrameSize(newSize); scheduleResize() }
    override func setBoundsSize(_ newSize: NSSize) { super.setBoundsSize(newSize); scheduleResize() }
    override func viewDidEndLiveResize() {
        super.viewDidEndLiveResize()
        scheduleResize()
        if let surface { ghostty_surface_refresh(surface) }
    }
    override func layout() { super.layout(); scheduleResize() }
    override func viewDidChangeBackingProperties() { super.viewDidChangeBackingProperties(); scheduleResize() }
    override func viewWillMove(toWindow newWindow: NSWindow?) {
        if let window { NotificationCenter.default.removeObserver(self, name: NSWindow.didChangeOcclusionStateNotification, object: window) }
        super.viewWillMove(toWindow: newWindow)
    }
    @objc private func updateAttachVisibility() {
        attachStatus?.setVisible(window?.occlusionState.contains(.visible) == true && !isHiddenOrHasHiddenAncestor)
    }
    override func viewDidHide() { super.viewDidHide(); updateAttachVisibility() }
    override func viewDidUnhide() { super.viewDidUnhide(); updateAttachVisibility() }
    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        if attachStatus != nil, let window {
            NotificationCenter.default.addObserver(self, selector: #selector(updateAttachVisibility), name: NSWindow.didChangeOcclusionStateNotification, object: window)
        }
        updateAttachVisibility()
        if let surface {
            ghostty_surface_set_occlusion(surface, window != nil)
            if window == nil { ghostty_surface_set_focus(surface, false) }
            scheduleResize()
            if window != nil { ghostty_surface_refresh(surface) }
        }
    }
    func refreshPresentation() {
        guard window != nil, let surface else { return }
        scheduleResize()
        ghostty_surface_set_occlusion(surface, true)
        ghostty_surface_refresh(surface)
        ghostty_surface_draw(surface)
    }
    private var contentScale: CGFloat?
    private var resizeScheduled = false
    private func scheduleResize() {
        guard window != nil, !resizeScheduled else { return }
        resizeScheduled = true
        DispatchQueue.main.async { [weak self] in
            guard let self else { return }
            self.resizeScheduled = false
            self.resizeSurface()
        }
    }
    private func resizeSurface() {
        guard window != nil, let surface, bounds.width > 0, bounds.height > 0 else { return }
        let scale = window?.backingScaleFactor ?? NSScreen.main?.backingScaleFactor ?? 2
        if contentScale != scale {
            ghostty_surface_set_content_scale(surface, scale, scale)
            contentScale = scale
        }
        let pixels = convertToBacking(bounds.size)
        let current = ghostty_surface_size(surface)
        let width = UInt32(pixels.width.rounded())
        let height = UInt32(pixels.height.rounded())
        if current.width_px != width || current.height_px != height {
            ghostty_surface_set_size(surface, width, height)
            ghostty_surface_refresh(surface)
        }
    }
    override func becomeFirstResponder() -> Bool { if let surface { ghostty_surface_set_focus(surface, true) }; onFocus?(); return true }
    override func resignFirstResponder() -> Bool { if let surface { ghostty_surface_set_focus(surface, false) }; return true }
    private func mods(_ flags: NSEvent.ModifierFlags) -> ghostty_input_mods_e {
        var bits: UInt32 = 0
        for (flag, value): (NSEvent.ModifierFlags, UInt32) in [(.shift, 1), (.control, 2), (.option, 4), (.command, 8), (.capsLock, 16)] {
            if flags.contains(flag) { bits |= value }
        }
        return ghostty_input_mods_e(rawValue: bits)
    }
    private func key(_ event: NSEvent, action: ghostty_input_action_e, text: String?, composing: Bool = false) {
        guard let surface else { return }
        var key = ghostty_input_key_s()
        key.action = action; key.keycode = UInt32(event.keyCode); key.mods = mods(event.modifierFlags)
        key.unshifted_codepoint = event.characters(byApplyingModifiers: [])?.unicodeScalars.first?.value ?? 0
        key.composing = composing
        if let text, !text.isEmpty, text.unicodeScalars.first!.value >= 0x20 {
            text.withCString { key.text = $0; _ = ghostty_surface_key(surface, key) }
        } else { _ = ghostty_surface_key(surface, key) }
    }
    // Match Discobox's paneKeymap: harnesses may disable extended keyboard
    // protocols, leaving modified Return indistinguishable from submission.
    private func enterChord(_ event: NSEvent) -> String? {
        guard event.keyCode == 36 || event.keyCode == 76 else { return nil }
        let modifiers = event.modifierFlags.intersection([.shift, .control, .option, .command])
        if modifiers == .shift { return "text:\\x1b\\r" }
        if modifiers == .control { return "text:\\n" }
        return nil
    }
    override func keyDown(with event: NSEvent) {
        guard !readOnly else { return }
        if !hasMarkedText(), let sequence = enterChord(event) {
            binding(sequence)
            return
        }
        let wasMarked = hasMarkedText()
        inputText = []
        interpretKeyEvents([event])
        let text = inputText ?? []; inputText = nil
        if text.isEmpty {
            key(event, action: event.isARepeat ? GHOSTTY_ACTION_REPEAT : GHOSTTY_ACTION_PRESS,
                text: event.terminalCharacters, composing: wasMarked || hasMarkedText())
        } else {
            for value in text { key(event, action: event.isARepeat ? GHOSTTY_ACTION_REPEAT : GHOSTTY_ACTION_PRESS, text: value) }
        }
    }
    override func keyUp(with event: NSEvent) {
        guard !readOnly else { return }
        if enterChord(event) != nil { return }
        key(event, action: GHOSTTY_ACTION_RELEASE, text: nil)
    }
    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        guard window?.firstResponder === self else { return false }
        if event.modifierFlags.intersection(.deviceIndependentFlagsMask) == .command {
            switch event.charactersIgnoringModifiers {
            case "c": copy(nil); return true
            case "v": paste(nil); return true
            case "a": selectAll(nil); return true
            default: return false
            }
        }
        // Claim plain Control chords so they reach the remote program instead
        // of the menus. Command-Control chords (Enter Full Screen, Emoji &
        // Symbols) and every chord while read-only continue through AppKit;
        // one no menu takes still arrives at keyDown afterwards.
        let flags = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
        if flags.contains(.control), !flags.contains(.command), !readOnly { keyDown(with: event); return true }
        return false
    }
    @objc func copy(_ sender: Any?) { binding("copy_to_clipboard") }
    @objc func paste(_ sender: Any?) { if !readOnly { binding("paste_from_clipboard") } }
    override func selectAll(_ sender: Any?) { binding("select_all") }
    @objc func validateUserInterfaceItem(_ item: NSValidatedUserInterfaceItem) -> Bool {
        switch item.action {
        case #selector(copy(_:)): return surface.map(ghostty_surface_has_selection) == true
        case #selector(paste(_:)): return !readOnly && surface != nil && NSPasteboard.general.string(forType: .string) != nil
        case #selector(selectAll(_:)): return surface != nil
        default: return false
        }
    }
    func sendLiteral(_ text: String) {
        guard !readOnly else { return }
        guard let surface else { return }
        text.withCString { ghostty_surface_text(surface, $0, UInt(text.utf8.count)) }
    }
    private func binding(_ name: String) { if let surface { name.withCString { _ = ghostty_surface_binding_action(surface, $0, UInt(name.utf8.count)) } } }
    override func mouseDown(with event: NSEvent) { window?.makeFirstResponder(self); mouse(event, button: GHOSTTY_MOUSE_LEFT, state: GHOSTTY_MOUSE_PRESS) }
    override func mouseUp(with event: NSEvent) { mouse(event, button: GHOSTTY_MOUSE_LEFT, state: GHOSTTY_MOUSE_RELEASE) }
    override func rightMouseDown(with event: NSEvent) { mouse(event, button: GHOSTTY_MOUSE_RIGHT, state: GHOSTTY_MOUSE_PRESS) }
    override func rightMouseUp(with event: NSEvent) { mouse(event, button: GHOSTTY_MOUSE_RIGHT, state: GHOSTTY_MOUSE_RELEASE) }
    override func mouseDragged(with event: NSEvent) { mouseMoved(with: event) }
    override func mouseMoved(with event: NSEvent) {
        guard let surface else { return }; let p = convert(event.locationInWindow, from: nil)
        ghostty_surface_mouse_pos(surface, p.x, p.y, mods(localMouseFlags(event.modifierFlags)))
    }
    private func localMouseFlags(_ flags: NSEvent.ModifierFlags) -> NSEvent.ModifierFlags {
        if readOnly, let surface, ghostty_surface_mouse_captured(surface) { return flags.union(.shift) }
        return flags
    }
    private func mouse(_ event: NSEvent, button: ghostty_input_mouse_button_e, state: ghostty_input_mouse_state_e) {
        mouseMoved(with: event); if let surface { _ = ghostty_surface_mouse_button(surface, state, button, mods(localMouseFlags(event.modifierFlags))) }
    }
    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        for area in trackingAreas { removeTrackingArea(area) }
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.activeInKeyWindow, .inVisibleRect, .mouseMoved], owner: self))
    }
    override func scrollWheel(with event: NSEvent) {
        if let surface { ghostty_surface_mouse_scroll(surface, event.scrollingDeltaX, event.scrollingDeltaY, event.hasPreciseScrollingDeltas ? 1 : 0) }
    }
    func insertText(_ string: Any, replacementRange: NSRange) {
        guard !readOnly else { return }
        let text = (string as? NSAttributedString)?.string ?? (string as? String ?? "")
        unmarkText()
        if inputText != nil { inputText!.append(text) }
        else if let surface { text.withCString { ghostty_surface_text(surface, $0, UInt(text.utf8.count)) } }
    }
    func setMarkedText(_ string: Any, selectedRange: NSRange, replacementRange: NSRange) {
        markedSelection = selectedRange
        marked = (string as? NSAttributedString) ?? NSAttributedString(string: string as? String ?? "")
        if let surface { marked.string.withCString { ghostty_surface_preedit(surface, $0, UInt(marked.string.utf8.count)) } }
    }
    func unmarkText() { marked = NSAttributedString(string: ""); if let surface { ghostty_surface_preedit(surface, nil, 0) } }
    func hasMarkedText() -> Bool { marked.length > 0 }
    func markedRange() -> NSRange { hasMarkedText() ? NSRange(location: 0, length: marked.length) : NSRange(location: NSNotFound, length: 0) }
    func selectedRange() -> NSRange { hasMarkedText() ? markedSelection : NSRange(location: NSNotFound, length: 0) }
    func validAttributesForMarkedText() -> [NSAttributedString.Key] { [] }
    func attributedSubstring(forProposedRange range: NSRange, actualRange: NSRangePointer?) -> NSAttributedString? { nil }
    func characterIndex(for point: NSPoint) -> Int { 0 }
    func firstRect(forCharacterRange range: NSRange, actualRange: NSRangePointer?) -> NSRect {
        var x = 0.0, y = 0.0, w = 0.0, h = 0.0
        if let surface { ghostty_surface_ime_point(surface, &x, &y, &w, &h) }
        return window?.convertToScreen(convert(NSRect(x: x, y: y, width: w, height: h), to: nil)) ?? .zero
    }
    override func doCommand(by selector: Selector) {} // Ghostty encodes control/navigation keys.
}

private extension NSEvent {
    /// Match Ghostty's AppKit adapter: arrows and function keys carry private
    /// use characters, not typed text. With extended keyboard reporting enabled,
    /// passing these as text bypasses navigation encoding for unmodified keys.
    var terminalCharacters: String? {
        guard let characters else { return nil }
        if characters.count == 1, let scalar = characters.unicodeScalars.first {
            if (0xF700...0xF8FF).contains(scalar.value) { return nil }
            // Ghostty applies Control itself; supply the underlying character.
            if scalar.value < 0x20 {
                return self.characters(byApplyingModifiers: modifierFlags.subtracting(.control))
            }
        }
        return characters
    }
}
