import SwiftUI
import DiscoboxCore

struct TokenRotationView: View {
    let request: CredentialDetailsRequest
    let computer: String
    let didRotate: () -> Void
    @Environment(ConnectionSession.self) private var workspace
    @Environment(\.dismiss) private var dismiss
    @State private var value = ""
    @State private var recordExpiry = false
    @State private var expiry = Date.now.addingTimeInterval(86400)
    @State private var busy = false
    @State private var rotated = false
    @State private var error: String?

    private var current: Bool {
        workspace.connectionState.isConnected && workspace.connectionState.connectionID == request.connection
    }
    private var canRotate: Bool {
        current && workspace.connectionState.connectionError == nil && !busy && !rotated &&
            !value.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && (!recordExpiry || expiry > .now)
    }

    var body: some View {
        StudioConfirmation(title: rotated ? "Token rotated" : "Rotate token", symbol: "key", subtitle: computer) {
            VStack(alignment: .leading, spacing: 14) {
                Text(request.secret["name"].string).font(.headline)
                if rotated {
                    Label("Discobox saved the replacement token.", systemImage: "checkmark.circle")
                } else {
                    Text("Paste the new token from your provider. Boxes using this shared credential will use the replacement with their existing grants.")
                    SecureField("New token value", text: $value).textFieldStyle(.roundedBorder)
                    Toggle("Record the new token’s expiry", isOn: $recordExpiry)
                    if recordExpiry {
                        DatePicker("Expires", selection: $expiry)
                    }
                    if !current {
                        Text("The connection changed. Reopen this credential on the intended computer.").foregroundStyle(.orange)
                    } else if let error { Text(error).foregroundStyle(.orange) }
                }
            }.disabled(busy)
        } footer: {
            HStack {
                if rotated {
                    Spacer()
                    Button("Done") { dismiss() }.keyboardShortcut(.defaultAction)
                } else {
                    Button("Cancel") { value = ""; dismiss() }.keyboardShortcut(.cancelAction).disabled(busy)
                    Spacer()
                    if busy { ProgressView().controlSize(.small) }
                    Button("Rotate token", action: rotate).buttonStyle(.borderedProminent)
                        .keyboardShortcut(.defaultAction).disabled(!canRotate)
                }
            }
        }
        .interactiveDismissDisabled(busy)
        .onDisappear { value = "" }
        .onChange(of: current) { if !current { value = "" } }
    }

    private func rotate() {
        guard canRotate else { return }
        let replacement = value
        let expiresAt = recordExpiry ? expiry : nil
        value = ""; error = nil; busy = true
        Task {
            defer { busy = false }
            guard current else { return }
            do {
                try await workspace.credentials.rotateToken(id: request.secret["id"].string, value: replacement, expiresAt: expiresAt)
                guard current else { return }
                rotated = true
                didRotate()
            } catch { self.error = error.localizedDescription }
        }
    }
}
