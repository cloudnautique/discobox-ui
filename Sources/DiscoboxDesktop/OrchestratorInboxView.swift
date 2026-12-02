import DiscoboxCore
import SwiftUI

struct OrchestratorInboxView: View {
    let families: [OrchestratorFamily]
    let selected: BoxLocation?
    let showTasks: () -> Void
    @Environment(Connections.self) private var connections
    @Environment(WorkspaceCommands.self) private var commands

    @State private var collapsed: Set<OrchestratorWork.State> = [.stopped]
    @State private var refreshing = false
    @State private var resourceHost: ConnectionSession?
    @Environment(ConnectionRuntimes.self) private var runtimes

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack {
                Menu {
                    Section("Pool resources and network settings") {
                        ForEach(connections.sessions) { host in
                            Button(host.profile.displayName) { resourceHost = host }.disabled(!host.connectionState.isConnected)
                        }
                    }
                } label: { Label("All computers", systemImage: "desktopcomputer") }
                    .menuStyle(.borderlessButton).fixedSize().help("Open a computer’s pool resources and network settings")
                Spacer()
                Button {
                    refreshing = true
                    Task {
                        await withTaskGroup(of: Void.self) { group in
                            for host in connections.sessions where host.connectionState.isConnected {
                                group.addTask { await host.refreshFromSidebar(includeDetails: false) }
                            }
                        }
                        refreshing = false
                    }
                } label: { Image(systemName: "arrow.clockwise") }
                    .buttonStyle(.borderless).disabled(refreshing).help("Refresh all computers")
                    .accessibilityLabel("Refresh all computers")
            }.padding(.horizontal, 16).padding(.vertical, 8)
            if families.isEmpty {
                ContentUnavailableView("No work yet", systemImage: "tray")
            } else {
                List {
                    ForEach(OrchestratorWork.State.allCases, id: \.self) { state in
                        let leads = families.filter { $0.state == state }
                        if !leads.isEmpty {
                            Section(isExpanded: Binding(get: { !collapsed.contains(state) }, set: { expanded in
                                if expanded { collapsed.remove(state) } else { collapsed.insert(state) }
                            })) {
                                ForEach(leads) { family in
                                    Button {
                                        showTasks()
                                        open(family.lead)
                                    } label: {
                                        HStack(alignment: .top, spacing: 5) {
                                            let lead = family.lead
                                            let source = family.statusSource
                                            BoxStatusLight(indicator: BoxIndicator(box: source.box, activity: source.activity ?? AgentActivity(box: source.box), power: source.power))
                                            VStack(alignment: .leading, spacing: 3) {
                                                Text(lead.title).font(.callout.weight(.medium)).lineLimit(2)
                                                Text(OrchestratorWork.statusLabel(for: source) + " · " + (source.id == lead.id ? lead.computer : source.title))
                                                    .font(.caption).foregroundStyle(.secondary)
                                                if let repo = lead.box.repository ?? lead.box.meta?.tags?["repo"] {
                                                    Text(repo).font(.caption2).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
                                                }
                                            }
                                            Spacer(minLength: 0)
                                            if family.taskCount > 0 {
                                                Label(String(family.taskCount), systemImage: "point.3.connected.trianglepath.dotted")
                                                    .font(.caption).foregroundStyle(.secondary).accessibilityLabel("\(family.taskCount) tasks")
                                            }
                                        }.padding(.vertical, 3).contentShape(Rectangle())
                                    }.buttonStyle(.plain)
                                        .listRowBackground(selected == family.id ? DiscoboxAppearance.selection : Color.clear)
                                        .accessibilityAddTraits(selected == family.id ? .isSelected : [])
                                        .accessibilityIdentifier("work.lead." + family.lead.box.id)
                                }
                            } header: { Text("\(state.title) · \(leads.count)") }
                        }
                    }
                }.listStyle(.sidebar)
            }
        }.frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .sheet(item: $resourceHost) { host in
            let runtime = runtimes.runtime(host.id)
            PoolResourcesView(computer: host.profile.displayName)
                .environment(host).environment(runtime.terminals).environment(runtime.forwards).environment(runtime.desktops)
        }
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
