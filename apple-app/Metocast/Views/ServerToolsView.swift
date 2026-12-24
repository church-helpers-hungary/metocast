import SwiftUI
import Metocast

/// The server's housekeeping, grouped by what it touches: recordings, the stream, the room and the server itself.
/// Video and audio processing has its own Media page.
struct ServerToolsView: View {
    let session: MetocastSession

    var body: some View {
        List {
            Section {
                tool("Uploads", systemImage: "arrow.up.circle") { UploadsView(session: session) }
                tool("Unassigned Recordings", systemImage: "questionmark.folder") { UntrackedRecordingsView(session: session) }
                tool("Transcripts", systemImage: "captions.bubble") { TranscriptsView(session: session) }
            } header: {
                Text("Recordings")
            } footer: {
                Text("Uploads and other background work, recordings that belong to no event yet, and the stored English transcripts.")
            }
            Section {
                tool("Caption Overlay", systemImage: "text.below.photo") { CaptionOverlayView(session: session) }
                tool("Device Alerts", systemImage: "bell.badge") { DeviceAlertsView(session: session) }
            } header: {
                Text("Stream")
            } footer: {
                Text("The captions OBS shows over the stream, and the OBS sources the server warns about when one goes missing.")
            }
            Section {
                tool("Remotes", systemImage: "av.remote") { RemotesView(session: session) }
            } header: {
                Text("Room")
            } footer: {
                Text("Saved RF and IR commands for the projector and the screen.")
            }
            Section {
                tool("Scheduled Jobs", systemImage: "clock.arrow.trianglehead.2.counterclockwise.rotate.90") { ScheduledJobsView(session: session) }
                tool("Core Log", systemImage: "doc.text") { CoreLogView(session: session) }
            } header: {
                Text("Server")
            } footer: {
                Text("What runs on a timer, and the server's own log for troubleshooting.")
            }
        }
        .navigationTitle("Server Tools")
    }

    private func tool(_ title: LocalizedStringKey, systemImage: String, @ViewBuilder destination: () -> some View) -> some View {
        NavigationLink { destination().windowActions() } label: { Label(title, systemImage: systemImage) }
            // A Mac list row link is otherwise an element of unknown role; the trait says it opens.
            .accessibilityAddTraits(.isButton)
    }
}

/// Jobs the server runs on a schedule. (Rules that react to devices are Settings → Automations.)
struct ScheduledJobsView: View {
    let session: MetocastSession
    @State private var jobs: [CronJobRecord] = []
    @State private var editing: CronJobRecord?
    @State private var isAdding = false
    @State private var failure: String?

    var body: some View {
        List {
            ForEach(jobs, id: \.id) { job in
                Button {
                    editing = job
                } label: {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(job.name)
                        Group {
                            if job.enabled {
                                Text(job.cronExpression)
                            } else {
                                Text("\(job.cronExpression) · off")
                            }
                        }
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .contextMenu {
                    Button("Delete", role: .destructive) {
                        Task {
                            try? await session.deleteCronJob(id: job.id)
                            await load()
                        }
                    }
                }
            }
            .onDelete { offsets in
                Task { await delete(offsets) }
            }
            if let failure {
                Label(failure, systemImage: "exclamationmark.triangle").foregroundStyle(.red)
            }
        }
        .overlay {
            if jobs.isEmpty {
                ContentUnavailableView("No Scheduled Jobs", systemImage: "clock", description: Text("Scheduled pulls and uploads show up here."))
            }
        }
        .navigationTitle("Scheduled Jobs")
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                Button("New Scheduled Job", systemImage: "plus") { isAdding = true }
            }
        }
        .sheet(isPresented: $isAdding) {
            CronJobEditor(session: session, job: nil) { Task { await load() } }
        }
        .sheet(item: $editing) { job in
            CronJobEditor(session: session, job: job) { Task { await load() } }
        }
        .task { await load() }
    }

    private func load() async {
        do {
            jobs = try await session.cronJobs()
            failure = nil
        } catch {
            failure = error.metocastMessage
        }
    }

    private func delete(_ offsets: IndexSet) async {
        for index in offsets {
            try? await session.deleteCronJob(id: jobs[index].id)
        }
        await load()
    }
}

extension CronJobRecord: @retroactive Identifiable {}

/// One scheduled job. The expression is the server's, so it is entered as it is stored.
private struct CronJobEditor: View {
    let session: MetocastSession
    let job: CronJobRecord?
    var onSaved: () -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var name = ""
    @State private var expression = "0 9 * * 0"
    @State private var enabled = true
    @State private var pullYoutube = false
    @State private var autoUpload = false
    @State private var failure: String?

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    LabeledContent("Name") {
                        TextField("Name", text: $name).multilineTextAlignment(.trailing).labelsHidden()
                    }
                    LabeledContent("Schedule") {
                        TextField("Schedule", text: $expression, prompt: Text("0 9 * * 0"))
                            .multilineTextAlignment(.trailing)
                            .labelsHidden()
                            #if os(iOS)
                            .textInputAutocapitalization(.never)
                            .autocorrectionDisabled()
                            #endif
                    }
                    Toggle("Enabled", isOn: $enabled)
                } footer: {
                    Text("Five cron fields: minute, hour, day, month, weekday.")
                }
                Section("What It Does") {
                    Toggle("Pull YouTube Content", isOn: $pullYoutube)
                    Toggle("Upload Flagged Recordings", isOn: $autoUpload)
                }
                if let failure {
                    Label(failure, systemImage: "exclamationmark.triangle").foregroundStyle(.red)
                }
            }
            .formStyle(.grouped)
            .navigationTitle(job == nil ? "New Scheduled Job" : "Scheduled Job")
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Save") { Task { await save() } }
                        .disabled(name.trimmed.isEmpty || expression.trimmed.isEmpty)
                }
            }
            .onAppear {
                guard let job else { return }
                name = job.name
                expression = job.cronExpression
                enabled = job.enabled
                pullYoutube = job.pullYoutube
                autoUpload = job.autoUpload
            }
        }
        #if os(macOS)
        .frame(minWidth: 420, minHeight: 360)
        #endif
    }

    private func save() async {
        do {
            try await session.saveCronJob(
                id: job?.id ?? "",
                job: CronJobRecord(
                    id: job?.id ?? "",
                    name: name.trimmed,
                    cronExpression: expression.trimmed,
                    enabled: enabled,
                    pullYoutube: pullYoutube,
                    autoUpload: autoUpload
                )
            )
            onSaved()
            dismiss()
        } catch {
            failure = error.metocastMessage
        }
    }
}

/// Each recording's uploads, what the upload workers are doing, and the jobs that failed.
private struct UploadsView: View {
    let session: MetocastSession
    @State private var queues: [QueueSummaryRecord] = []
    @State private var jobs: [String: [QueueJobRecord]] = [:]
    @State private var failure: String?

    var body: some View {
        List {
            Section {
                Button("Run Uploads Now", systemImage: "arrow.up.circle") {
                    Task {
                        do { try await session.triggerUploads() } catch { failure = error.metocastMessage }
                    }
                }
            }
            let uploaded = session.recentRecordings.filter { !$0.uploads.isEmpty }
            if !uploaded.isEmpty {
                Section("Recordings") {
                    UploadsList(session: session, recordings: uploaded)
                }
            }
            ForEach(queues, id: \.queue) { queue in
                Section(queue.queue.capitalized) {
                    Text("\(queue.pending) waiting · \(queue.processing) running · \(queue.succeeded) done · \(queue.dead) failed")
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                    ForEach(jobs[queue.queue] ?? [], id: \.id) { job in
                        VStack(alignment: .leading, spacing: 4) {
                            Text("\(job.jobType) · \(job.status)")
                            if let error = job.lastError {
                                Text(error).font(.subheadline).foregroundStyle(.red).lineLimit(3)
                            }
                            if job.status == "dead" {
                                HStack {
                                    Button("Retry") { Task { try? await session.retryJob(id: job.id); await load() } }
                                    Button("Discard", role: .destructive) { Task { try? await session.purgeJob(id: job.id); await load() } }
                                }
                                .font(.subheadline)
                                .buttonStyle(.bordered)
                            }
                        }
                    }
                }
            }
            if let failure {
                Label(failure, systemImage: "exclamationmark.triangle").foregroundStyle(.red)
            }
        }
        .overlay {
            if queues.isEmpty && !session.recentRecordings.contains(where: { !$0.uploads.isEmpty }) {
                ContentUnavailableView("Nothing Queued", systemImage: "tray", description: Text("Uploads and other background work show up here."))
            }
        }
        .navigationTitle("Uploads")
        .refreshable { await load() }
        .task { await load() }
    }

    private func load() async {
        await session.loadRecordings()
        do {
            queues = try await session.queues()
            for queue in queues {
                // Only the interesting ones: a queue of finished jobs is noise.
                jobs[queue.queue] = try await session.queueJobs(queue.queue)
                    .filter { $0.status != "succeeded" }
            }
            failure = nil
        } catch {
            failure = error.metocastMessage
        }
    }
}

/// The saved RF and IR commands, for the projector and the screen.
private struct RemotesView: View {
    let session: MetocastSession
    @State private var commands: [BroadlinkCommandRecord] = []
    @State private var failure: String?
    @State private var sent: String?

    var body: some View {
        List {
            ForEach(commands, id: \.id) { command in
                Button {
                    Task { await send(command) }
                } label: {
                    LabeledContent {
                        if sent == command.id {
                            Image(systemName: "checkmark").foregroundStyle(.green).accessibilityLabel("Sent")
                        }
                    } label: {
                        Text(command.name)
                        if !command.category.isEmpty {
                            Text(command.category.capitalized)
                        }
                    }
                    .contentShape(.rect)
                }
                .buttonStyle(.plain)
            }
            if let failure {
                Label(failure, systemImage: "exclamationmark.triangle").foregroundStyle(.red)
            }
        }
        .overlay {
            if commands.isEmpty {
                ContentUnavailableView(
                    "No Commands",
                    systemImage: "av.remote",
                    description: Text("Commands learned on the server show up here.")
                )
            }
        }
        .navigationTitle("Remotes")
        .task { await load() }
    }

    private func load() async {
        do {
            commands = try await session.broadlinkCommands()
            failure = nil
        } catch {
            failure = error.metocastMessage
        }
    }

    private func send(_ command: BroadlinkCommandRecord) async {
        do {
            try await session.sendBroadlinkCommand(id: command.id)
            sent = command.id
            try? await Task.sleep(for: .seconds(2))
            if sent == command.id { sent = nil }
        } catch {
            failure = error.metocastMessage
        }
    }
}

/// The OBS sources the server watches, so it can warn when one goes missing.
private struct DeviceAlertsView: View {
    let session: MetocastSession
    @State private var isScanning = false

    var body: some View {
        List {
            Section {
                ForEach(session.deviceAlerts, id: \.id) { listener in
                    VStack(alignment: .leading, spacing: 2) {
                        Text(listener.friendlyName)
                        Text("\(listener.deviceItemName) · \(listener.category.replacing("_", with: " "))")
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                    }
                    .contextMenu {
                        Button("Stop Watching", role: .destructive) {
                            session.alerts(.delete(id: listener.id))
                            session.alerts(.list)
                        }
                    }
                }
                .onDelete { offsets in
                    for index in offsets {
                        session.alerts(.delete(id: session.deviceAlerts[index].id))
                    }
                    session.alerts(.list)
                }
            } footer: {
                Text("The server warns when a watched source stops appearing in OBS.")
            }
            Section {
                Button(isScanning ? "Scanning…" : "Scan OBS Devices", systemImage: "arrow.clockwise") {
                    isScanning = true
                    session.alerts(.scan)
                    Task {
                        try? await Task.sleep(for: .seconds(3))
                        isScanning = false
                    }
                }
                .disabled(session.connectors["obs"]?.status != .connected)
            } footer: {
                if session.connectors["obs"]?.status != .connected {
                    Text("Connect OBS to scan its devices.")
                }
            }
        }
        .overlay {
            if session.deviceAlerts.isEmpty {
                ContentUnavailableView(
                    "No Watched Sources",
                    systemImage: "bell.slash",
                    description: Text("Sources added on the server show up here.")
                )
            }
        }
        .navigationTitle("Device Alerts")
        .task { session.alerts(.list) }
    }
}

/// Recordings the server found that belong to no event yet.
private struct UntrackedRecordingsView: View {
    let session: MetocastSession
    @State private var recordings: [UntrackedRecordingRecord] = []
    @State private var assigning: UntrackedRecordingRecord?
    @State private var failure: String?

    var body: some View {
        List {
            ForEach(recordings, id: \.id) { recording in
                VStack(alignment: .leading, spacing: 4) {
                    Text(recording.fileName)
                    Text(ByteCountFormatter.string(fromByteCount: recording.fileSize, countStyle: .file))
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                    Button("Assign to an Event") { assigning = recording }
                        .font(.subheadline)
                }
                .contextMenu {
                    Button("Delete", role: .destructive) {
                        Task {
                            try? await session.deleteUntracked(id: recording.id)
                            await load()
                        }
                    }
                }
            }
            .onDelete { offsets in
                Task {
                    for index in offsets { try? await session.deleteUntracked(id: recordings[index].id) }
                    await load()
                }
            }
            if let failure {
                Label(failure, systemImage: "exclamationmark.triangle").foregroundStyle(.red)
            }
        }
        .overlay {
            if recordings.isEmpty {
                ContentUnavailableView(
                    "Nothing Unassigned",
                    systemImage: "folder",
                    description: Text("Recordings the server can't match to an event show up here.")
                )
            }
        }
        .navigationTitle("Unassigned")
        .sheet(item: $assigning) { recording in
            EventPicker(session: session) { event in
                Task {
                    do {
                        try await session.assignUntracked(id: recording.id, eventId: event.id)
                        await load()
                    } catch {
                        failure = error.metocastMessage
                    }
                }
            }
        }
        .task { await load() }
    }

    private func load() async {
        do {
            recordings = try await session.untrackedRecordings()
            failure = nil
        } catch {
            failure = error.metocastMessage
        }
    }
}

extension UntrackedRecordingRecord: @retroactive Identifiable {}

/// Picks one of the server's events.
struct EventPicker: View {
    let session: MetocastSession
    let onPick: (EventSummaryRecord) -> Void
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            List(session.events, id: \.id) { event in
                Button {
                    onPick(event)
                    dismiss()
                } label: {
                    EventRow(event: event).contentShape(.rect)
                }
                .buttonStyle(.plain)
            }
            .overlay {
                if session.events.isEmpty {
                    ContentUnavailableView("No Events", systemImage: "calendar")
                }
            }
            .navigationTitle("Choose an Event")
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
            }
            .task { await session.refresh() }
        }
        #if os(macOS)
        .frame(minWidth: 420, minHeight: 480)
        #endif
    }
}

/// The browser source OBS shows over the stream. This builds its address.
private struct CaptionOverlayView: View {
    let session: MetocastSession
    @State private var boldText = ""
    @State private var lightText = ""
    @State private var resolution = "1080p"
    @State private var showLogo = true
    @State private var copied = false

    private var url: String {
        var components = URLComponents(string: session.baseURL.hasSuffix("/") ? session.baseURL + "caption" : session.baseURL + "/caption")
        components?.queryItems = [
            URLQueryItem(name: "resolution", value: resolution == "4k" ? "4k" : "1080p"),
            URLQueryItem(name: "showLogo", value: showLogo ? "true" : "false"),
            URLQueryItem(name: "bold", value: boldText),
            URLQueryItem(name: "light", value: lightText),
        ]
        return components?.url?.absoluteString ?? ""
    }

    var body: some View {
        Form {
            Section {
                TextField("Bold Text", text: $boldText)
                TextField("Light Text", text: $lightText)
                Picker("Resolution", selection: $resolution) {
                    Text("1080p").tag("1080p")
                    Text("4K").tag("4k")
                }
                Toggle("Show Logo", isOn: $showLogo)
            } footer: {
                Text("The bar shows this text. Its logo is the one for light backgrounds, set in Presentation Settings.")
            }
            Section {
                Text(url).font(.footnote.monospaced()).textSelection(.enabled)
                Button(copied ? "Copied" : "Copy Address", systemImage: "doc.on.doc") {
                    #if os(macOS)
                    NSPasteboard.general.clearContents()
                    NSPasteboard.general.setString(url, forType: .string)
                    #else
                    UIPasteboard.general.string = url
                    #endif
                    copied = true
                    Task {
                        try? await Task.sleep(for: .seconds(2))
                        copied = false
                    }
                }
            } footer: {
                Text("Add it in OBS as a Browser source.")
            }
        }
        .formStyle(.grouped)
        .navigationTitle("Caption Overlay")
    }
}

/// The core's own log, when the core has one.
private struct CoreLogView: View {
    @Environment(AppModel.self) private var model
    let session: MetocastSession
    @State private var log = ""
    @State private var failure: String?

    var body: some View {
        ScrollView {
            Text(failure ?? log)
                .font(.footnote.monospaced())
                .textSelection(.enabled)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding()
        }
        .navigationTitle("Core Log")
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                Button("Reload", systemImage: "arrow.clockwise") { Task { await load() } }
            }
        }
        .task { await load() }
    }

    private func load() async {
        do {
            log = try await session.applicationLog()
            failure = log.isEmpty ? String(localized: "The log is empty.") : nil
        } catch {
            // A headless core keeps no log of its own, and the refusal alone leaves the
            // reader with nowhere to go, so name where the helper's output is kept.
            failure = error.metocastMessage + "\n\n" + Self.whereTheLogIs(hosting: model.mode == .server)
        }
    }

    /// The helper prints to its output, which this Mac keeps when it is the one hosting.
    private static func whereTheLogIs(hosting: Bool) -> String {
        hosting
            ? String(localized: "This Mac runs the core as a helper, which keeps its output in Settings → Server Log.")
            : String(localized: "The core runs on another machine. Its output is in the Server Log on the Mac hosting it.")
    }
}
