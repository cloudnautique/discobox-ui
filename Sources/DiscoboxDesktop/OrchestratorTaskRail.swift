import DiscoboxCore
import SwiftUI

struct OrchestratorTaskRail: View {
    let family: OrchestratorFamily
    @Binding var taskBox: BoxLocation?
    @Binding var showServices: Bool
    @Environment(ConnectionSession.self) private var workspace
    @Environment(WorkspaceCommands.self) private var commands

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if showServices, let box = workspace.selection.selectedBox {
                HStack {
                    VStack(alignment: .leading) {
                        Label("Network services", systemImage: "network").font(.headline)
                        Text(box.sidebarTitle).font(.caption).foregroundStyle(.secondary)
                    }
                    Spacer()
                    Button { showServices = false } label: { Image(systemName: "xmark") }
                        .buttonStyle(.borderless).accessibilityLabel("Close network services")
                }.padding(12)
                Divider()
                ServicesView(box: box).id(box.id)
            } else if let taskBox, let task = family.work.lazy.flatMap(\.boxes).first(where: { $0.id == taskBox }),
               task.box.id != workspace.selection.sandboxID {
                Button {
                    self.taskBox = nil
                    if let layout = commands.currentLayout, !layout.isSplit || layout.agentFocused {
                        commands.requestAgentFocus(in: layout)
                    }
                } label: { Label("Tasks", systemImage: "chevron.left") }
                    .buttonStyle(.borderless).padding(12)
                Divider()
                TaskBoxPane(box: task).id(task.id)
            } else {
                HStack {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("Tasks · \(family.taskCount)").font(.headline)
                        Text(family.lead.title).font(.caption).foregroundStyle(.secondary)
                    }
                    Spacer()
                    Button { showServices = true } label: { Label("Services", systemImage: "network") }
                        .buttonStyle(.borderless).help("Show network services for the main box")
                }.padding(12)
                Divider()
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 10) {
                        ForEach(family.work) { work in
                            if work.issue != nil || !work.pullRequests.isEmpty {
                                Text(work.title).font(.caption.weight(.semibold)).foregroundStyle(.secondary)
                                ViewThatFits(in: .horizontal) {
                                    HStack { references(work) }
                                    VStack(alignment: .leading) { references(work) }
                                }
                            }
                            ForEach(work.boxes.filter { $0.id != family.id }) { box in
                                let inMain = workspace.selection.sandboxID == box.box.id
                                Button { taskBox = box.id } label: {
                                    VStack(alignment: .leading, spacing: 5) {
                                        HStack {
                                            Text(box.title).font(.callout.weight(.semibold))
                                            Spacer()
                                            Image(systemName: inMain ? "checkmark" : "chevron.right").font(.caption)
                                        }
                                        Text(status(box)).font(.caption).foregroundStyle(.secondary)
                                        if let message = box.activity?.message, !message.isEmpty {
                                            Text(message).font(.caption).lineLimit(3)
                                        }
                                    }.frame(maxWidth: .infinity, alignment: .leading).padding(10)
                                        .background(DiscoboxAppearance.chrome, in: RoundedRectangle(cornerRadius: 6))
                                        .contentShape(Rectangle())
                                }.buttonStyle(.plain).disabled(inMain)
                                    .accessibilityIdentifier("work.task." + box.box.id)
                            }
                        }
                        if family.taskCount == 0 {
                            Text("No child boxes reported.").font(.callout).foregroundStyle(.secondary)
                        }
                    }.padding(12)
                }
            }
        }.frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            .background(DiscoboxAppearance.surface)
    }

    @ViewBuilder private func references(_ work: OrchestratorWork) -> some View {
        if let issue = work.issue, let url = work.githubURL(number: issue, isPull: false) {
            Link("Issue #\(issue)", destination: url).font(.caption)
        }
        ForEach(work.pullRequests.sorted(), id: \.self) { pr in
            if let url = work.githubURL(number: pr, isPull: true) {
                Link("PR #\(pr)", destination: url).font(.caption)
            }
        }
    }

    private func status(_ box: ConnectedBox) -> String {
        [box.box.meta?.tags?["job"], OrchestratorWork.statusLabel(for: box)].compactMap { $0 }.joined(separator: " · ")
    }
}

private struct TaskBoxPane: View {
    enum Tab: String, CaseIterable { case terminal = "Terminal", files = "Files", changes = "Changes", services = "Services" }
    let box: ConnectedBox
    @Environment(ConnectionSession.self) private var workspace
    @Environment(WorkspaceCommands.self) private var commands
    @State private var selection: BoxSelectionStore?
    @State private var tab = Tab.terminal
    @State private var diff: Exec?
    @State private var error: String?
    @State private var reload = 0

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(box.title).font(.headline).lineLimit(2)
            if let activity = box.activity, activity.approvalCount > 0 {
                Button("Review approvals (\(activity.approvalCount))") {
                    commands.reviewApprovals(for: box.box.id, on: workspace)
                }
            }
            Picker("Task view", selection: $tab) {
                ForEach(Tab.allCases, id: \.self) { Text($0.rawValue).tag($0) }
            }.labelsHidden().pickerStyle(.segmented)
            if let selection {
                content(selection)
                    .id(ObjectIdentifier(selection))
                    .onChange(of: tab, initial: true) {
                        if tab == .changes { openDiff(in: selection) }
                    }
            } else {
                ProgressView("Loading task…").frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }.padding(8).frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            .task(id: "\(box.box.isRunning)-\(reload)") {
                let reader = workspace.makeTaskSelection()
                selection = nil
                diff = nil
                error = nil
                await reader.selectBox(box.box.id)
                if !Task.isCancelled { selection = reader }
            }
    }

    @ViewBuilder private func content(_ selection: BoxSelectionStore) -> some View {
        switch tab {
        case .terminal:
            if let exec = selection.execs.first(where: { $0.primary == true }) ?? selection.execs.first(where: { !$0.isShell }) {
                ConsoleView(terminal: exec, boxSelection: selection, focused: true, onFocus: {})
            } else {
                ContentUnavailableView("Task terminal unavailable", systemImage: "terminal", description: Text(selection.detailError ?? box.power.label))
                Button("Reload terminal") { reload += 1 }
            }
        case .services:
            ServicesView(box: box.box, boxSelection: selection)
        case .files:
            if box.box.isRunning { FilesView(boxSelection: selection) }
            else { ContentUnavailableView("Files unavailable", systemImage: "folder", description: Text(box.power.label)) }
        case .changes:
            if !box.box.isRunning { ContentUnavailableView("Changes unavailable", systemImage: "arrow.triangle.branch", description: Text(box.power.label)) }
            else if let diff { ConsoleView(terminal: diff, boxSelection: selection, focused: true, onFocus: {}) }
            else if let error {
                ContentUnavailableView("Changes unavailable", systemImage: "arrow.triangle.branch", description: Text(error))
                Button("Try again") { self.error = nil; openDiff(in: selection) }
            } else {
                ProgressView("Opening changes…")
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
    }

    private func openDiff(in reader: BoxSelectionStore) {
        guard box.box.isRunning, diff == nil, error == nil, !reader.isOpeningSession else { return }
        Task {
            do {
                try await reader.openSession(tool: "ai.discobox.diff")
                guard selection === reader else { return }
                diff = reader.selectedExec
            } catch {
                if selection === reader { self.error = error.localizedDescription }
            }
        }
    }
}
