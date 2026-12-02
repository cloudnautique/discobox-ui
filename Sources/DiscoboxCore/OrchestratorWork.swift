import Foundation

/// An issue belongs to a repository and an orchestrator on a particular computer.
public struct OrchestratorWork: Identifiable {
    public struct ID: Hashable {
        let root: BoxLocation
        let repository: String
        let issue: Int?
        let pull: Int?
    }
    public enum State: Int, CaseIterable {
        case needsYou, transitioning, working, ready, running, stopped, unknown
        public var title: String {
            switch self {
            case .needsYou: "Needs you"
            case .working: "Working"
            case .ready: "Ready"
            case .transitioning: "Changing state"
            case .running: "Running"
            case .stopped: "Stopped"
            case .unknown: "Status unknown"
            }
        }
    }
    public let id: ID
    public let orchestrator: ConnectedBox
    public private(set) var boxes: [ConnectedBox] = []
    public private(set) var pullRequests: Set<Int> = []
    public private(set) var state: State = .unknown

    public var title: String {
        if let issue = id.issue { return "\(id.repository) #\(issue)" }
        if let pull = id.pull { return "\(id.repository) PR #\(pull)" }
        return orchestrator.title
    }
    public var issue: Int? { id.issue }
    public func githubURL(number: Int, isPull: Bool) -> URL? {
        guard id.repository.wholeMatch(of: /[A-Za-z0-9_-]+\/[A-Za-z0-9_.-]+/) != nil,
              ![".", ".."].contains(String(id.repository.split(separator: "/").last ?? "")) else { return nil }
        return URL(string: "https://github.com/\(id.repository)/\(isPull ? "pull" : "issues")/\(number)")
    }

    public static func state(of box: ConnectedBox) -> State {
        let tags = box.box.meta?.tags ?? [:]
        if let activity = box.activity, activity.approvalCount > 0, activity.state == .approval { return .needsYou }
        guard box.power.isCurrent else { return .unknown }
        if box.needsAttention || box.box.matchesAttention || box.activity?.needsYou == true || tags["needs-input"] != nil || tags["blocked"] != nil { return .needsYou }
        if box.box.lifecycle.isTransitioning || box.box.lifecycle == .pending { return .transitioning }
        if tags["ready"] != nil { return .ready }
        if box.activity?.isWorking == true { return .working }
        if box.power.isRunning { return .running }
        if box.box.lifecycle == .stopped { return .stopped }
        return .unknown
    }

    public static func statusLabel(for item: ConnectedBox) -> String {
        if let activity = item.activity, activity.approvalCount > 0, activity.state == .approval { return activity.label }
        guard item.power.isCurrent else { return item.power.label }
        if let activity = item.activity, activity.needsYou { return activity.label }
        if item.box.needsRepair { return item.box.status }
        if item.box.runningWarning != nil { return "Running with a warning" }
        let tags = item.box.meta?.tags ?? [:]
        if tags["blocked"] != nil { return "Blocked" }
        if tags["needs-input"] != nil { return "Needs input" }
        guard item.power.isRunning else { return item.power.label }
        if tags["ready"] != nil { return "Ready" }
        if let activity = item.activity, activity.state != .unavailable { return activity.label }
        return "Running · activity unknown"
    }

    public static func groups(in boxes: [ConnectedBox]) -> [Self] {
        let outline = BoxParentOutline(boxes.filter { !$0.box.isArchived && !$0.box.isDeleted })
        var path: [ID] = []
        var groups: [ID: Self] = [:]
        var root: ConnectedBox?
        for row in outline.visibleRows(collapsed: []) {
            if row.depth == 0 { root = row.item }
            guard let root else { continue }
            path.removeLast(path.count - row.depth)
            let tags = row.item.box.meta?.tags ?? [:]
            let repository = tags["repo"] ?? ""
            let issue = tags["issue"].flatMap(Int.init).flatMap { $0 > 0 ? $0 : nil }
            let pull = tags["pr"].flatMap(Int.init).flatMap { $0 > 0 ? $0 : nil }
            let inherited = path.last ?? ID(root: root.id, repository: "", issue: nil, pull: nil)
            let hasReference = !repository.isEmpty && (issue != nil || pull != nil)
            let id = hasReference ? ID(root: root.id, repository: repository, issue: issue, pull: issue == nil ? pull : nil) : inherited
            path.append(id)
            groups[id, default: Self(id: id, orchestrator: root)].boxes.append(row.item)
            if let pull, hasReference { groups[id]?.pullRequests.insert(pull) }
            let state = state(of: row.item)
            if let current = groups[id]?.state, state.rawValue < current.rawValue { groups[id]?.state = state }
        }
        return groups.values.sorted {
            if $0.state != $1.state { return $0.state.rawValue < $1.state.rawValue }
            let titleOrder = $0.title.localizedStandardCompare($1.title)
            if titleOrder != .orderedSame { return titleOrder == .orderedAscending }
            if $0.id.root.connection != $1.id.root.connection { return $0.id.root.connection < $1.id.root.connection }
            return $0.id.root.box < $1.id.root.box
        }
    }
}

/// Sidebar selection is a lead box. Its task rail contains every related work
/// item, including children that carry a different issue or no tags at all.
public struct OrchestratorFamily: Identifiable {
    public var id: BoxLocation { lead.id }
    public let lead: ConnectedBox
    public let work: [OrchestratorWork]
    public var state: OrchestratorWork.State { work[0].state }
    /// A child can put its idle or stopped lead in the Working or Needs you section.
    public var statusSource: ConnectedBox {
        if OrchestratorWork.state(of: lead) == state { return lead }
        return work[0].boxes.first { OrchestratorWork.state(of: $0) == state } ?? lead
    }
    public var taskCount: Int { work.reduce(-1) { $0 + $1.boxes.count } }
    public func contains(_ location: BoxLocation) -> Bool {
        work.contains { $0.boxes.contains { $0.id == location } }
    }

    public static func families(in boxes: [ConnectedBox]) -> [Self] {
        let grouped = Dictionary(grouping: OrchestratorWork.groups(in: boxes)) { $0.orchestrator.id }
        return grouped.values.map { Self(lead: $0[0].orchestrator, work: $0) }.sorted {
            if $0.state != $1.state { return $0.state.rawValue < $1.state.rawValue }
            let title = $0.lead.title.localizedStandardCompare($1.lead.title)
            if title != .orderedSame { return title == .orderedAscending }
            return ($0.id.connection, $0.id.box) < ($1.id.connection, $1.id.box)
        }
    }
}
