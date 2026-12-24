import SwiftUI
import Metocast
#if os(iOS)
import SafariServices
#endif

/// Every connector the server can run, with its state. Picking one opens its settings.
struct ConnectorsView: View {
    let session: MetocastSession

    var body: some View {
        let connectors = session.configurableConnectors
        List {
            ForEach(ConnectorCategory.allCases, id: \.self) { category in
                let members = connectors.filter { ConnectorInfo(id: $0.id).category == category }
                if !members.isEmpty {
                    Section {
                        ForEach(members, id: \.id) { row($0) }
                    } header: {
                        Text(category.title)
                    } footer: {
                        if !category.footer.isEmpty { Text(category.footer) }
                    }
                }
            }
        }
        .navigationTitle("Connectors")
    }

    private func row(_ connector: ConnectorNameRecord) -> some View {
        NavigationLink {
            ConnectorFormView(session: session, connector: connector.id, name: String(localized: String.LocalizationValue(connector.name)))
                .windowActions()
        } label: {
            LabeledContent {
                if let status = session.connectors[connector.id] {
                    Label(status.title, systemImage: status.symbol)
                        .foregroundStyle(status.color)
                        .labelStyle(.titleAndIcon)
                        .font(.subheadline)
                }
            } label: {
                Label(String(localized: String.LocalizationValue(connector.name)), systemImage: ConnectorInfo(id: connector.id).icon)
            }
        }
        // A Mac list row link is otherwise an element of unknown role.
        .accessibilityAddTraits(.isButton)
    }
}

/// One connector's settings, built from the fields the bridge says it has. Secrets can be
/// replaced or forgotten, never read back.
struct ConnectorFormView: View {
    @Environment(AppModel.self) private var model
    let session: MetocastSession
    let connector: String
    let name: String
    @Environment(\.openURL) private var openURL
    @State private var fields: [ConfigFieldRecord] = []
    @State private var values: [String: String] = [:]
    /// What the server sent, so leaving can tell whether anything changed.
    @State private var loaded: [String: String] = [:]
    @State private var saved = false
    @State private var isChoosingFolder = false
    @State private var folderKey = ""
    @State private var cleared: Set<String> = []
    /// The secret fields show what they hold, so it can be read and copied.
    @State private var showsSecrets = false
    @State private var isLoading = true
    @State private var isSaving = false
    @State private var failure: String?
    @State private var discovered: [DiscoveredDeviceRecord] = []
    @State private var isDiscovering = false
    @State private var activeListener: OAuthLoopbackListener?
    @State private var isShowingAuthSheet = false
    @State private var authSheetURL: URL?

    /// The tool that finds this connector's device on the network, when it has one.
    private var discoveryTool: DiscoveryTool? {
        switch connector {
        case "atem": .atem
        case "middlecontrol": .middlecontrol
        case "blackmagic-camera": .camera
        case "broadlink": .broadlink
        default: nil
        }
    }

    /// Devices that stream on their own and take the YouTube destination from the server.
    private var youtubePush: ProductionControl? {
        switch connector {
        case "blackmagic-camera": .cameraPushYoutube
        case "atem": .atemPushYoutube
        default: nil
        }
    }

    private var signsIn: Bool { ConnectorInfo(id: connector).signsIn }

    /// Only the Mac that runs the server can read stored secrets back.
    private var canShowSecrets: Bool {
        #if os(macOS)
        model.mode == .server && fields.contains { $0.kind == .secret }
        #else
        false
        #endif
    }

    private var isDirty: Bool { values != loaded || !cleared.isEmpty }

    var body: some View {
        Form {
            if let status = session.connectors[connector] {
                Section {
                    LabeledContent("State") {
                        Text(status.title).foregroundStyle(status.color)
                    }
                    if let message = status.detail {
                        Text(message).foregroundStyle(.secondary)
                    }
                }
            }
            if let failure {
                Section {
                    Label(failure, systemImage: "exclamationmark.triangle").foregroundStyle(.red)
                }
            }
            Section {
                ForEach(fields, id: \.key) { field in
                    row(field)
                }
            } footer: {
                if !canShowSecrets, fields.contains(where: { $0.kind == .secret }) {
                    Text("Saved passwords and keys stay on the server and are never shown again.")
                }
            }
            if discoveryTool != nil {
                Section("Find on the Network") {
                    Button(isDiscovering ? "Scanning…" : "Discover Devices", systemImage: "antenna.radiowaves.left.and.right") {
                        Task { await discover() }
                    }
                    .disabled(isDiscovering)
                    ForEach(discovered, id: \.id) { device in
                        Button {
                            values["host"] = device.host
                            if device.port > 0 { values["port"] = String(device.port) }
                        } label: {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(device.name.isEmpty ? device.host : device.name)
                                Text(device.port == 0 ? device.host : "\(device.host):\(device.port)")
                                    .font(.subheadline)
                                    .foregroundStyle(.secondary)
                            }
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .contentShape(.rect)
                        }
                        .buttonStyle(.plain)
                    }
                }
            }
            if let push = youtubePush {
                let deviceReady = session.connectors[connector]?.status == .connected
                let youtubeReady = session.connectors["youtube"]?.status == .connected
                Section {
                    Button("Send YouTube Stream Settings", systemImage: "arrow.up.forward.square") {
                        session.control(push)
                    }
                    .disabled(!deviceReady || !youtubeReady)
                } header: {
                    Text("YouTube Stream")
                } footer: {
                    if !deviceReady {
                        Text("Connect the \(name) first.")
                    } else if !youtubeReady {
                        Text("Sign in to YouTube under Connectors first.")
                    } else {
                        Text("Sets the \(name)'s streaming destination to your YouTube channel's stream address and key.")
                    }
                }
            }
            #if os(macOS)
            if canShowSecrets {
                Section {
                    if showsSecrets {
                        Button("Hide Secrets", systemImage: "eye.slash") { showsSecrets = false }
                    } else {
                        Button("Show Stored Secrets", systemImage: "eye") { Task { await reveal() } }
                    }
                } footer: {
                    Text("Only this Mac can read back what it stored.")
                }
            }
            #endif
            #if os(macOS)
            if connector == "mcp", model.mode == .server {
                AgentSetupSection(
                    url: model.server.localURL + "/mcp",
                    token: model.server.token,
                    agents: session.clients.filter { $0.label.hasPrefix("MCP") }
                )
            }
            #endif
            if signsIn {
                Section {
                    Button("Sign In…", systemImage: "person.badge.key") {
                        Task { await signIn() }
                    }
                    Button("Sign Out", role: .destructive) {
                        Task { await signOut() }
                    }
                } footer: {
                    Text("Sign-in opens a browser and finishes on the server.")
                }
            }
        }
        .formStyle(.grouped)
        .navigationTitle(name)
        .toolbar {
            ToolbarItem(placement: .confirmationAction) {
                Button(saved ? "Saved" : "Save", systemImage: saved ? "checkmark.circle.fill" : "checkmark") {
                    Task { await save() }
                }
                .labelStyle(.titleAndIcon)
                .pointingHand()
                // Stays enabled while it says Saved, so the confirmation is not drawn greyed out.
                .disabled(isLoading || isSaving || !(isDirty || saved))
            }
        }
        .overlay {
            if isLoading { ProgressView().controlSize(.extraLarge) }
        }
        .task(id: connector) { await load() }
        // Leaving saves, like System Settings: it is the one hook the Mac sidebar, iOS Back and
        // closing the window all go through, where a "Save changes?" prompt would need each of them.
        .onDisappear {
            activeListener?.cancel()
            activeListener = nil
            saveOnLeave()
        }
        .serverFolderPrompt(
            "Choose Folder",
            message: "Type the folder's path on the server's Mac.",
            isPresented: $isChoosingFolder
        ) { folder in
            values[folderKey] = folder
        }
        #if os(iOS)
        .sheet(isPresented: $isShowingAuthSheet, onDismiss: {
            activeListener?.cancel()
            activeListener = nil
        }) {
            if let authSheetURL {
                SafariView(url: authSheetURL) {
                    isShowingAuthSheet = false
                    activeListener?.cancel()
                    activeListener = nil
                }
                .ignoresSafeArea()
            }
        }
        #endif
    }

    @ViewBuilder
    private func row(_ field: ConfigFieldRecord) -> some View {
        // The core names its fields in English; Localizable.xcstrings has them as manual entries.
        let label = String(localized: String.LocalizationValue(field.label))
        switch field.kind {
        case .toggle:
            Toggle(label, isOn: Binding(
                get: { values[field.key] == "true" },
                set: { values[field.key] = $0 ? "true" : "false" }
            ))
        case .number:
            LabeledContent(label) {
                TextField(label, text: binding(field.key))
                    .multilineTextAlignment(.trailing)
                    .labelsHidden()
                    #if os(iOS)
                    .keyboardType(.numberPad)
                    #endif
            }
        case .text:
            LabeledContent(label) {
                TextField(label, text: binding(field.key))
                    .multilineTextAlignment(.trailing)
                    .labelsHidden()
                    #if os(iOS)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                    #endif
                // ponytail: folders are told apart by key name; give the core a folder kind if one is missed.
                if field.key.lowercased().hasSuffix("directory") || field.key.lowercased().hasSuffix("folder") {
                    Button("Choose Folder…", systemImage: "folder") {
                        folderKey = field.key
                        isChoosingFolder = true
                    }
                    .labelStyle(.iconOnly)
                    .buttonStyle(.glass)
                    .pointingHand()
                }
            }
        case .secret:
            VStack(alignment: .leading, spacing: 4) {
                LabeledContent(label) {
                    let isStored = field.isSet && !cleared.contains(field.key)
                    // A secure field can be neither read nor copied from.
                    if showsSecrets, !Redaction.isOn {
                        TextField(label, text: binding(field.key), prompt: Text(isStored ? "Stored" : "None"))
                            .multilineTextAlignment(.trailing)
                            .labelsHidden()
                            .autocorrectionDisabled()
                    } else {
                        SecureField(label, text: binding(field.key), prompt: Text(isStored ? "Stored" : "None"))
                            .multilineTextAlignment(.trailing)
                            .labelsHidden()
                            .accessibilityValue(isStored ? "Stored" : "Not set")
                    }
                }
                if field.isSet, values[field.key].orEmpty.isEmpty {
                    Button(cleared.contains(field.key) ? "Keep Stored \(label)" : "Forget Stored \(label)") {
                        if cleared.contains(field.key) { cleared.remove(field.key) } else { cleared.insert(field.key) }
                    }
                    .font(.subheadline)
                }
            }
        }
    }

    private func binding(_ key: String) -> Binding<String> {
        Binding(get: { values[key] ?? "" }, set: { values[key] = $0 })
    }

    private func load() async {
        isLoading = true
        defer { isLoading = false }
        do {
            fields = try await session.connectorForm(connector)
            values = Dictionary(uniqueKeysWithValues: fields.map { ($0.key, $0.value) })
            loaded = values
            cleared = []
            showsSecrets = false
            failure = nil
        } catch {
            failure = error.metocastMessage
        }
    }

    private var changes: [ConfigValueRecord] {
        fields.map { field in
            ConfigValueRecord(key: field.key, value: values[field.key] ?? "", clear: cleared.contains(field.key))
        }
    }

    private func save() async {
        isSaving = true
        defer { isSaving = false }
        do {
            try await session.saveConnector(connector, values: changes)
            await load()
            saved = true
            try? await Task.sleep(for: .seconds(2))
            saved = false
        } catch {
            failure = error.metocastMessage
        }
    }

    /// The form is gone by the time this fails, so the failure goes to a system banner.
    private func saveOnLeave() {
        guard isDirty, !isLoading, !isSaving else { return }
        let values = changes
        Task { [session, connector, name] in
            do {
                try await session.saveConnector(connector, values: values)
            } catch {
                SystemNotice.post(String(localized: "Couldn't save \(name): \(error.metocastMessage)"), opening: .settings)
            }
        }
    }

    private func discover() async {
        guard let tool = discoveryTool else { return }
        isDiscovering = true
        defer { isDiscovering = false }
        do {
            discovered = try await session.discover(tool).devices
            failure = discovered.isEmpty ? String(localized: "No devices answered. Enter the address by hand.") : nil
        } catch {
            failure = error.metocastMessage
        }
    }

    #if os(macOS)
    /// Fills the secret fields in with what the server stored, which needs this run's admin
    /// token and a request from this Mac itself.
    private func reveal() async {
        do {
            for field in try await session.connectorSecrets(connector, adminToken: model.server.adminToken)
            // Keeps a new secret that was typed but not saved yet.
            where values[field.key].orEmpty.isEmpty {
                values[field.key] = field.value
                // Looking at a secret is not a change to save.
                loaded[field.key] = field.value
            }
            showsSecrets = true
            failure = nil
        } catch {
            failure = error.metocastMessage
        }
    }
    #endif

    private func signIn() async {
        do {
            guard let url = try await session.authURL(connector) else {
                failure = String(localized: "The server did not send a usable sign-in address.")
                return
            }
            failure = nil

            #if os(macOS)
            if model.mode == .server {
                openURL(url)
                return
            }
            #endif

            let listener = OAuthLoopbackListener()
            activeListener = listener
            try listener.start()

            #if os(iOS)
            authSheetURL = url
            isShowingAuthSheet = true
            #else
            openURL(url)
            #endif

            let result = try await listener.waitForCallback()
            activeListener = nil
            #if os(iOS)
            isShowingAuthSheet = false
            authSheetURL = nil
            #endif

            try await session.submitOAuthCallback(code: result.code, state: result.state)
        } catch is CancellationError {
            activeListener?.cancel()
            activeListener = nil
        } catch let listenerError as OAuthLoopbackListener.ListenerError {
            if listenerError != .cancelled {
                failure = listenerError.localizedDescription
            }
            closeSignIn()
        } catch {
            failure = error.metocastMessage
            closeSignIn()
        }
    }

    /// Sign-out failures used to be dropped, so the button looked like it had worked.
    /// A failure shows on this page, so the browser sheet over it has to go.
    private func closeSignIn() {
        activeListener = nil
        #if os(iOS)
        isShowingAuthSheet = false
        authSheetURL = nil
        #endif
    }

    private func signOut() async {
        do {
            try await session.signOut(connector)
            failure = nil
        } catch {
            failure = error.metocastMessage
        }
    }
}

#if os(iOS)
private struct SafariView: UIViewControllerRepresentable {
    let url: URL
    let onDismiss: () -> Void

    func makeUIViewController(context: Context) -> SFSafariViewController {
        let controller = SFSafariViewController(url: url)
        controller.delegate = context.coordinator
        return controller
    }

    func updateUIViewController(_ uiViewController: SFSafariViewController, context: Context) {}

    func makeCoordinator() -> Coordinator { Coordinator(onDismiss: onDismiss) }

    final class Coordinator: NSObject, SFSafariViewControllerDelegate {
        let onDismiss: () -> Void
        init(onDismiss: @escaping () -> Void) { self.onDismiss = onDismiss }
        func safariViewControllerDidFinish(_ controller: SFSafariViewController) { onDismiss() }
    }
}
#endif

extension Optional where Wrapped == String {
    var orEmpty: String { self ?? "" }
}

#if os(macOS)
/// How to point an MCP client at this server, and who is connected. The copied text carries the
/// access token, so it is never shown on screen.
private struct AgentSetupSection: View {
    let url: String
    let token: String
    let agents: [ConnectedClientRecord]
    @State private var copied: String?
    @State private var testing = false
    @State private var testResult: String?

    private var claudeCode: String {
        "claude mcp add --transport http metocast \(url) --header \"Authorization: Bearer \(token)\""
    }

    /// Claude Desktop only starts programs, so it starts the bridge inside this app. Nothing else
    /// has to be installed. The path is the stable link the app keeps, not a path into the bundle.
    private var claudeDesktop: String {
        let config: [String: Any] = ["mcpServers": ["metocast": [
            "command": ServerHost.bridgeLink.path,
            "args": ["mcp-stdio"],
            "env": ["METOCAST_MCP_URL": url, "METOCAST_MCP_TOKEN": token],
        ]]]
        let json = try? JSONSerialization.data(withJSONObject: config, options: [.sortedKeys, .withoutEscapingSlashes])
        return String(decoding: json ?? Data(), as: UTF8.self)
    }

    var body: some View {
        Section {
            LabeledContent("Address") {
                Text(url).font(.footnote.monospaced()).textSelection(.enabled)
            }
            copyButton(String(localized: "Copy Command for Claude Code"), text: claudeCode)
            copyButton(String(localized: "Copy Config for Claude Desktop"), text: claudeDesktop)
            Button("Install in Claude Desktop", systemImage: "square.and.arrow.down", action: installExtension)
            copyButton(String(localized: "Copy Access Token"), text: token)
            Button("Test Connection", systemImage: "checkmark.circle") { Task { await test() } }
                .disabled(testing)
            if let testResult {
                Text(testResult).font(.footnote).foregroundStyle(.secondary).textSelection(.enabled)
            }
            if let helper = ServerHost.helper {
                Button("Show Bridge in Finder", systemImage: "folder") {
                    NSWorkspace.shared.activateFileViewerSelecting([helper])
                }
            }
        } header: {
            Text("Connect an Agent")
        } footer: {
            Text("The copied text contains this server's access token. Paste it into your agent's settings and nowhere else. Save the switches above first.")
        }
        Section("Connected Agents") {
            if agents.isEmpty {
                Text("No agent connected").foregroundStyle(.secondary)
            }
            ForEach(agents, id: \.id) { agent in
                Text(agent.label)
            }
        }
    }

    /// Opens the extension that ships in the app, which Claude Desktop offers to install. It asks
    /// for the access token, which the button above copies.
    private func installExtension() {
        guard let package = Bundle.main.url(forResource: "Metocast", withExtension: "mcpb") else {
            testResult = String(localized: "The Claude Desktop extension is missing from this build.")
            return
        }
        if !NSWorkspace.shared.open(package) {
            NSWorkspace.shared.activateFileViewerSelecting([package])
        }
    }

    /// Runs the bridge's own check, the same one support asks for: `metocast-server mcp-stdio --check`.
    private func test() async {
        guard let helper = ServerHost.helper else {
            testResult = String(localized: "The bridge is missing from this build.")
            return
        }
        testing = true
        defer { testing = false }
        let environment = ["METOCAST_MCP_URL": url, "METOCAST_MCP_TOKEN": token]
        testResult = await Task.detached {
            let process = Process()
            process.executableURL = helper
            process.arguments = ["mcp-stdio", "--check"]
            process.environment = environment
            let output = Pipe()
            process.standardOutput = output
            process.standardError = output
            do {
                try process.run()
            } catch {
                return String(localized: "Couldn't start the bridge: \(error.localizedDescription)")
            }
            let text = String(decoding: output.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)
            process.waitUntilExit()
            return text.trimmingCharacters(in: .whitespacesAndNewlines)
        }.value
    }

    private func copyButton(_ title: String, text: String) -> some View {
        Button(copied == title ? String(localized: "Copied") : title, systemImage: "doc.on.doc") {
            NSPasteboard.general.clearContents()
            NSPasteboard.general.setString(text, forType: .string)
            copied = title
            Task {
                try? await Task.sleep(for: .seconds(2))
                copied = nil
            }
        }
    }
}
#endif
