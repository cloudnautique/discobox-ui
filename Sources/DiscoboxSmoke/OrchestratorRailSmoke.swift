#if DEBUG
import AppKit
import DiscoboxCore
@testable import DiscoboxUI

@MainActor enum OrchestratorRailSmoke {
    static func run(connections: Connections, session: ConnectionSession, store: TerminalStore, forwards: ServiceForwards, commands: WorkspaceCommands) async throws {
        try await session.commands.performBoxAction(.start, boxID: "demo-api", connection: session.connectionState.connectionID)
        await session.selection.selectBox("demo-tests")
        try await wait { commands.window?.contentView != nil }
        let window = commands.window!
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
        func click(_ point: NSPoint) {
            for type in [NSEvent.EventType.leftMouseDown, .leftMouseUp] {
                let event = NSEvent.mouseEvent(with: type, location: point, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                                               windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)!
                NSApp.postEvent(event, atStart: false)
            }
        }
        func views(_ view: NSView) -> [NSView] { [view] + view.subviews.flatMap(views) }
        try await wait {
            guard let root = window.contentView,
                  let picker = views(root).compactMap({ $0 as? NSSegmentedControl }).first(where: { $0.segmentCount == 2 && $0.label(forSegment: 1) == "Work inbox" })
            else { return false }
            picker.selectedSegment = 1
            return picker.sendAction(picker.action, to: picker.target)
        }
        func clickLead() async throws {
            let families = OrchestratorFamily.families(in: connections.qualifiedBoxes)
            let rows: [String?] = OrchestratorWork.State.allCases.flatMap { state -> [String?] in
                let ids = families.filter { $0.state == state }.map { Optional($0.lead.box.id) }
                return ids.isEmpty ? [] : [nil] + (state == .stopped ? [] : ids)
            }
            guard let index = rows.firstIndex(of: "demo-ui"), let root = window.contentView else { throw DiscoboxError("Missing lead") }
            func tableView() -> NSTableView? {
                views(root).compactMap { $0 as? NSOutlineView }.first { $0.numberOfRows == rows.count }
            }
            try await wait { tableView() != nil }
            let table = tableView()!
            let frame = table.convert(table.rect(ofRow: index), to: nil)
            click(NSPoint(x: frame.midX, y: frame.midY))
        }
        try await wait { window.contentView.map { views($0).contains { $0 is NSOutlineView } } == true }
        try await clickLead()
        try await wait { session.selection.sandboxID == "demo-ui" }

        func terminal(_ box: String) -> GhosttyTerminalView? {
            store.existing(.init(connection: session.connectionState.connectionID, endpoint: session.connectionState.transportEndpoint,
                                 project: session.connectionState.projectID ?? "", box: box, exec: "agent-1", demo: true))?.view
        }
        try await wait { terminal("demo-ui")?.window === window }
        guard let main = terminal("demo-ui"), let root = window.contentView else { throw DiscoboxError("Missing main terminal") }
        let right = main.convert(main.bounds, to: nil).maxX
        guard let rail = views(root).compactMap({ $0 as? NSScrollView }).first(where: {
            $0.convert($0.bounds, to: nil).minX >= right && $0.bounds.width > 180
        }) else { throw DiscoboxError("Missing right task list") }
        let list = rail.convert(rail.visibleRect, to: nil)
        click(NSPoint(x: list.midX, y: list.maxY - 32))
        try await wait {
            guard let parent = terminal("demo-ui"), let child = terminal("demo-api") else { return false }
            return parent.window === window && child.window === window && child !== parent &&
                parent.convert(parent.bounds, to: nil).maxX <= child.convert(child.bounds, to: nil).minX
        }
        try await wait { window.firstResponder === terminal("demo-api") }
        if let child = terminal("demo-api"), child.surface != nil {
            try await wait { child.outputText().contains("Unicode: café 日本語") }
            for type in [NSEvent.EventType.keyDown, .keyUp] {
                let event = NSEvent.keyEvent(with: type, location: .zero, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                                             windowNumber: window.windowNumber, context: nil, characters: "z", charactersIgnoringModifiers: "z",
                                             isARepeat: false, keyCode: 6)!
                NSApp.postEvent(event, atStart: false)
            }
            try await wait { child.outputText().contains("> z") }
            guard main.outputText().contains("> z") == false else { throw DiscoboxError("Worker input reached lead terminal") }
            print("ORCHESTRATOR_CHILD_TYPED_OK")
        }
        guard let tabs = views(root).compactMap({ $0 as? NSSegmentedControl }).first(where: {
            $0.segmentCount == 4 && $0.label(forSegment: 1) == "Files"
        }) else { throw DiscoboxError("Missing task tools") }
        tabs.selectedSegment = 1
        _ = tabs.sendAction(tabs.action, to: tabs.target)
        try await wait { views(root).contains { ($0 as? NSTextField)?.placeholderString == "Folder path" } }
        tabs.selectedSegment = 3
        _ = tabs.sendAction(tabs.action, to: tabs.target)
        try await wait {
            forwards.existingSession(box: "demo-api", workspace: session)?.ports.contains { $0.port == 5173 } == true
        }
        guard session.selection.sandboxID == "demo-ui" else { throw DiscoboxError("Task replaced lead selection") }
        try await clickLead()
        try await wait { terminal("demo-api")?.window == nil && terminal("demo-ui")?.window === window }
        print("ORCHESTRATOR_RAIL_OK: single-click lead, child terminal alongside lead, return to task list")
        fflush(stdout)
        exit(0)
    }

    private static func wait(line: Int = #line, _ predicate: () -> Bool) async throws {
        for _ in 0..<100 {
            if predicate() { return }
            try await Task.sleep(for: .milliseconds(50))
        }
        throw DiscoboxError("Orchestrator rail fixture timed out at line \(line)")
    }
}
#endif
