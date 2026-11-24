import DiscoboxCore
import SwiftUI

struct OrchestratorInboxView: View {
    let families: [OrchestratorFamily]
    let selected: BoxLocation?
    let showTasks: () -> Void
    @Environment(Connections.self) private var connections
    @Environment(WorkspaceCommands.self) private var commands

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Text("Across connected computers").font(.caption).foregroundStyle(.secondary)
                .padding(.horizontal, 16).padding(.vertical, 10)
            if families.isEmpty {
                ContentUnavailableView("No work yet", systemImage: "tray")
            } else {
                List {
                    ForEach(OrchestratorWork.State.allCases, id: \.self) { state in
                        let leads = families.filter { $0.state == state }
                        if !leads.isEmpty {
                            Section(state.title) {
                                ForEach(leads) { family in
                                    Button {
                                        showTasks()
                                        open(family.lead)
                                    } label: {
                                        VStack(alignment: .leading, spacing: 4) {
                                            Text(family.lead.title).font(.callout.weight(.medium)).lineLimit(2)
                                            Text("\(family.lead.computer) · \(family.taskCount) \(family.taskCount == 1 ? "task" : "tasks")")
                                                .font(.caption).foregroundStyle(.secondary)
                                        }.frame(maxWidth: .infinity, alignment: .leading).padding(6)
                                            .contentShape(Rectangle())
                                    }.buttonStyle(.plain)
                                        .listRowBackground(selected == family.id ? DiscoboxAppearance.selection : Color.clear)
                                        .accessibilityAddTraits(selected == family.id ? .isSelected : [])
                                        .accessibilityIdentifier("work.lead." + family.lead.box.id)
                                }
                            }
                        }
                    }
                }.listStyle(.sidebar)
            }
        }.frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }

    private func open(_ box: ConnectedBox) {
        guard let host = connections.session(box.location.connection) else { return }
        let generation = host.connectionState.connectionID
        commands.restoreAgentLayout()
        commands.showInspector = false
        Task {
            await connections.selectBox(box.location)
            guard connections.active === host, host.connectionState.connectionID == generation,
                  host.selection.sandboxID == box.location.box else { return }
            commands.install(workspace: host, connections: connections)
            commands.perform(.agent)
        }
    }
}
