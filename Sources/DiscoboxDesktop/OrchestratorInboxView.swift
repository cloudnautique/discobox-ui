import DiscoboxCore
import SwiftUI

struct OrchestratorInboxView: View {
    @Environment(Connections.self) private var connections
    @Environment(WorkspaceCommands.self) private var commands
    @State private var expanded: Set<OrchestratorWork.ID> = []

    var body: some View {
        let work = OrchestratorWork.groups(in: connections.qualifiedBoxes)
        VStack(alignment: .leading, spacing: 0) {
            Text("Across connected computers").font(.caption).foregroundStyle(.secondary)
                .padding(.horizontal, 16).padding(.vertical, 10)
            if work.isEmpty {
                ContentUnavailableView("No work yet", systemImage: "tray")
            } else {
                List {
                    ForEach(OrchestratorWork.State.allCases, id: \.self) { state in
                        let items = work.filter { $0.state == state }
                        if !items.isEmpty {
                            Section(state.title) {
                                ForEach(items) { item in
                                    DisclosureGroup(isExpanded: Binding(
                                        get: { expanded.contains(item.id) },
                                        set: { if $0 { expanded.insert(item.id) } else { expanded.remove(item.id) } }
                                    )) {
                                        ForEach(item.boxes) { box in
                                            let selected = connections.activeID == box.location.connection && connections.active.selection.sandboxID == box.location.box
                                            Button { open(box) } label: {
                                                VStack(alignment: .leading, spacing: 3) {
                                                    HStack {
                                                        Text(box.title).lineLimit(2)
                                                        if selected { Image(systemName: "checkmark").foregroundStyle(.tint) }
                                                    }
                                                    Text(status(box)).font(.caption).foregroundStyle(.secondary)
                                                }.frame(maxWidth: .infinity, alignment: .leading).contentShape(Rectangle())
                                            }.buttonStyle(.plain).padding(.vertical, 3)
                                                .accessibilityAddTraits(selected ? .isSelected : [])
                                        }
                                        if !item.boxes.contains(where: { $0.id == item.orchestrator.id }) {
                                            Button("Open orchestrator") { open(item.orchestrator) }.buttonStyle(.link)
                                        }
                                        if let issue = item.issue, let url = item.githubURL(number: issue, isPull: false) {
                                            Link("Issue #\(issue)", destination: url)
                                        }
                                        ForEach(item.pullRequests.sorted(), id: \.self) { pr in
                                            if let url = item.githubURL(number: pr, isPull: true) { Link("PR #\(pr)", destination: url) }
                                        }
                                    } label: {
                                        VStack(alignment: .leading, spacing: 3) {
                                            Text(item.title).font(.callout.weight(.medium)).lineLimit(2)
                                            Text([item.title == item.orchestrator.title ? nil : item.orchestrator.title, item.orchestrator.computer].compactMap { $0 }.joined(separator: " · "))
                                                .font(.caption).foregroundStyle(.secondary).lineLimit(1)
                                        }.padding(.vertical, 3)
                                    }
                                }
                            }
                        }
                    }
                }.listStyle(.sidebar)
            }
        }.frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }

    private func status(_ box: ConnectedBox) -> String {
        let tags = box.box.meta?.tags ?? [:]
        let state = tags["needs-input"] != nil ? "Needs input" : tags["blocked"] != nil ? "Blocked" : tags["ready"] != nil ? "Ready" : nil
        return [tags["job"], state, box.activity?.label ?? box.power.label].compactMap { $0 }.joined(separator: " · ")
    }

    private func open(_ box: ConnectedBox) {
        guard let host = connections.session(box.location.connection) else { return }
        let generation = host.connectionState.connectionID
        Task {
            await connections.selectBox(box.location)
            guard connections.active === host, host.connectionState.connectionID == generation,
                  host.selection.sandboxID == box.location.box else { return }
            commands.install(workspace: host, connections: connections)
            commands.perform(.agent)
        }
    }
}
