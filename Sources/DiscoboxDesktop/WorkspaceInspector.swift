import SwiftUI
import AppKit
import DiscoboxCore

struct AppearanceSettings: View {
    @AppStorage(DiscoboxAppearance.preferenceKey) private var appearance = DiscoboxAppearance.Mode.system
    @AppStorage("inspectorCompactRail") private var compactRail = true
    @AppStorage("confirmShellClose") private var confirmShellClose = true
    var body: some View {
        Form {
            Section("Appearance") {
                Picker("Theme", selection: $appearance) {
                    ForEach(DiscoboxAppearance.Mode.allCases) { mode in Text(mode.title).tag(mode) }
                }.pickerStyle(.segmented)
                    .accessibilityIdentifier("appearance.theme")
                Text("System follows your Mac’s appearance. Applies to app windows and dialogs; terminal palettes stay independent.")
                    .font(.caption).foregroundStyle(.secondary)
            }
            Section("Terminals") {
                Toggle("Confirm before closing a shell", isOn: $confirmShellClose)
                Text("Closing a shell ends its running process. Additional agent terminals always require confirmation.").font(.caption).foregroundStyle(.secondary)
            }
            Section("Inspector") {
                StudioMenuField(title: "When inspector is collapsed", selection: Binding(get: { compactRail ? "rail" : "hidden" }, set: { compactRail = $0 == "rail" }), options: [
                    .init(id: "rail", title: "Show compact rail"),
                    .init(id: "hidden", title: "Hide completely")
                ])
                Text("The compact rail keeps the selected box’s services one click away. Change Toggle Inspector in Keybindings to customize its shortcut.")
                    .font(.caption).foregroundStyle(.secondary)
            }
        }.formStyle(.grouped).scrollContentBackground(.hidden).background(DiscoboxAppearance.surface).tint(DiscoboxAppearance.accent)
    }
}

struct WorkspaceInspector: View {
    let box: Sandbox
    @Environment(WorkspaceCommands.self) private var commands
    var body: some View {
        @Bindable var commands = commands
        VStack(spacing: 0) {
            HStack {
                Picker("Inspector section", selection: $commands.inspectorSection) {
                    Text("Services").tag("services")
                    Text("Box").tag("box")
                    Text("Tags").tag("tags")
                }.pickerStyle(.segmented).labelsHidden()
                Button { commands.showInspector = false } label: { Image(systemName: "xmark").font(.caption2) }
                    .buttonStyle(.borderless).help("Close inspector").accessibilityLabel("Close inspector")
            }.padding(.horizontal, 12).frame(height: 42)
            Divider()
            switch commands.inspectorSection {
            case "box": BoxInspector(box: box)
            case "tags":
                ScrollView {
                    VStack(alignment: .leading, spacing: 12) {
                        Text("Tags").font(.headline)
                        let tags = box.meta?.tags ?? [:]
                        if tags.isEmpty { Text("No tags on this box.").foregroundStyle(.secondary) }
                        ForEach(tags.keys.sorted(), id: \.self) { key in
                            HStack(alignment: .top) {
                                Image(systemName: "tag").foregroundStyle(.secondary)
                                VStack(alignment: .leading, spacing: 3) {
                                    Text(key).fontWeight(.medium)
                                    if let value = tags[key], !value.isEmpty {
                                        Text(value).foregroundStyle(.secondary).textSelection(.enabled)
                                    }
                                }
                                Spacer(minLength: 0)
                            }.padding(8).studioCard()
                        }
                        Text("Use Filter by tag in the boxes menu to narrow your list.")
                            .font(.caption).foregroundStyle(.secondary)
                    }.padding(16).frame(maxWidth: .infinity, alignment: .leading)
                }
            default: ServicesView(box: box)
            }
        }.frame(maxWidth: .infinity, maxHeight: .infinity).background(DiscoboxAppearance.canvas)
    }
}

struct ServiceRail: View {
    let box: Sandbox
    var showPorts: (() -> Void)? = nil
    @Environment(ConnectionSession.self) private var workspace
    @Environment(WorkspaceCommands.self) private var commands
    @Environment(ServiceForwards.self) private var forwards
    @Environment(DesktopWindows.self) private var desktops
    private var session: ServiceForwardSession? {
        live ? forwards.existingSession(box: box.id, workspace: workspace) : nil
    }
    private var live: Bool { workspace.selection.sandboxID == box.id && box.isRunning && !workspace.pending.pendingBoxActions.contains(box.id) }
    var body: some View {
        HStack(spacing: 0) {
            Divider()
            VStack(spacing: 10) {
                if let showPorts {
                    Button(action: showPorts) {
                        VStack(spacing: 3) { Image(systemName: "network"); Text("Ports").font(.caption2) }
                    }.help("Show network services").accessibilityLabel("Show network services")
                }
                ScrollView {
                    VStack(spacing: 12) {
                        if session?.loading == true { ProgressView().controlSize(.mini) }
                        if let error = session?.error {
                            Button { if let showPorts { showPorts() } else { commands.openServices() } } label: { Image(systemName: "exclamationmark.triangle").foregroundStyle(.orange) }.help(error)
                        }
                        ForEach(session?.ports ?? []) { port in
                            Button { open(port) } label: {
                                VStack(spacing: 3) {
                                    Image(systemName: port.isDesktop ? "desktopcomputer" : port.protocol == "udp" ? "network" : "globe")
                                        .font(.title3)
                                    if !port.isDesktop { Text(String(port.local)).font(.system(.caption2, design: .monospaced)) }
                                }.frame(width: 44, height: 36).contentShape(Rectangle())
                            }
                            .disabled(!live || workspace.connectionState.isDemo)
                            .help("\(port.serviceName.isEmpty ? "Port \(port.port)" : port.serviceName)\nBox port: \(port.port) (\(port.protocol.uppercased()))\nOn this computer: \(port.address)")
                            .accessibilityLabel(port.isDesktop ? "Open desktop" : "Open \(port.serviceName), Mac port \(port.local), box port \(port.port)")
                            .contextMenu {
                                if port.browserURL(as: "http") != nil {
                                    Button("Open as HTTP") { open(port, scheme: "http") }
                                    Button("Open as HTTPS") { open(port, scheme: "https") }
                                    Divider()
                                }
                                Button("Copy Address") { copy(port) }
                            }
                        }
                    }.padding(.vertical, 4)
                }
                Spacer(minLength: 0)
            }.frame(width: 52)
        }.background(DiscoboxAppearance.chrome)
        .buttonStyle(.borderless)
        .task(id: "\(workspace.connectionState.transportEndpoint)-\(workspace.connectionState.connectionID)-\(workspace.connectionState.projectID ?? "")-\(box.id)-\(live)") {
            if live { _ = forwards.session(box: box.id, workspace: workspace) }
        }
    }
    private func copy(_ port: ServicePort) {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(port.browserURL?.absoluteString ?? port.address, forType: .string)
    }
    private func open(_ port: ServicePort, scheme: String? = nil) {
        guard live, !workspace.connectionState.isDemo else { return }
        guard let url = scheme.flatMap({ port.browserURL(as: $0) }) ?? port.browserURL ?? port.browserURL(as: "http") else {
            copy(port); return
        }
        if port.isDesktop { desktops.open(url: url, box: box) }
        else { NSWorkspace.shared.open(url) }
    }
}
