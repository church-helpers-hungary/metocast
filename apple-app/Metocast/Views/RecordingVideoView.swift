import SwiftUI
import UniformTypeIdentifiers
import Metocast

/// What a recording's YouTube video says, and its captions, before or after the upload.
struct RecordingVideoView: View {
    let session: MetocastSession
    let recording: RecordingRecord
    /// The event's own texts, used where the recording has none.
    let eventTitle: String
    let eventTitleEn: String
    let eventDescription: String
    let changed: () -> Void

    @Environment(\.dismiss) private var dismiss
    @State private var details: RecordingDetailsRecord
    @State private var captionLanguage = "en"
    @State private var offset = 0.0
    /// Blank for the lag in the OpenAI settings.
    @State private var delay: Double?
    @State private var job: QueueJobRecord?
    @State private var isChoosingFile = false
    @State private var isBusy = false
    @State private var result: String?
    @State private var failure: String?

    init(
        session: MetocastSession,
        recording: RecordingRecord,
        eventTitle: String,
        eventTitleEn: String,
        eventDescription: String,
        changed: @escaping () -> Void
    ) {
        self.session = session
        self.recording = recording
        self.eventTitle = eventTitle
        self.eventTitleEn = eventTitleEn
        self.eventDescription = eventDescription
        self.changed = changed
        _details = State(initialValue: RecordingDetailsRecord(
            customTitle: recording.customTitle,
            customDescription: recording.customDescription,
            customTitleEn: recording.customTitleEn,
            customDescriptionEn: recording.customDescriptionEn,
            language: recording.language.isEmpty ? "hu" : recording.language
        ))
    }

    private var isUploaded: Bool { recording.isOnYouTube(session.uploads(of: recording)) }

    /// Only video and AAC files can be decoded for AI captions.
    private var isDecodable: Bool {
        ["mov", "mp4", "m4a"].contains((recording.filePath as NSString).pathExtension.lowercased())
    }

    private static let captionTypes = ["srt", "vtt"].compactMap { UTType(filenameExtension: $0) }

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    TextField("Title", text: $details.customTitle, prompt: Text(verbatim: eventTitle))
                    description("Description", text: $details.customDescription, prompt: eventDescription)
                } footer: {
                    Text("Leave a field blank to use the event's text.")
                }
                Section {
                    TextField("English Title", text: $details.customTitleEn, prompt: Text(verbatim: eventTitleEn))
                    description("English Description", text: $details.customDescriptionEn, prompt: "")
                }
                Section {
                    languagePicker("Video Language", selection: $details.language)
                } footer: {
                    Text("Set on this video only; the channel's default stays as it is.")
                }
                Section {
                    Button(isUploaded ? "Update on YouTube" : "Save", systemImage: isUploaded ? "arrow.up.circle" : "checkmark") {
                        run(save)
                    }
                } footer: {
                    if !isUploaded {
                        Text("Not on YouTube yet. What you save here goes up with the video.")
                    }
                }
                captionsSection
                if result != nil || failure != nil {
                    Section {
                        if let result {
                            Label(result, systemImage: "checkmark.circle").foregroundStyle(.green)
                        }
                        if let failure {
                            Label(failure, systemImage: "exclamationmark.triangle").foregroundStyle(.red)
                        }
                    }
                }
            }
            .formStyle(.grouped)
            .disabled(isBusy)
            .navigationTitle("YouTube Video")
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Close") { dismiss() }
                }
                if isBusy {
                    ToolbarItem(placement: .primaryAction) { ProgressView().controlSize(.small) }
                }
            }
            .fileImporter(isPresented: $isChoosingFile, allowedContentTypes: Self.captionTypes) { picked in
                run { try await add(picked.get()) }
            }
        }
        #if os(macOS)
        .frame(minWidth: 520, minHeight: 640)
        #endif
        // A caption job ran a step: read it again.
        .task(id: session.captionsRevision) { await loadJob() }
    }

    private var captionsSection: some View {
        Section {
            if let job {
                if job.status == "dead" {
                    Label(job.lastError ?? String(localized: "AI captions failed."), systemImage: "exclamationmark.triangle")
                        .foregroundStyle(.red)
                } else {
                    Label("AI captions are queued or being made.", systemImage: "hourglass")
                }
            }
            languagePicker("Caption Language", selection: $captionLanguage)
            LabeledContent("Shift (seconds)") {
                TextField("Shift (seconds)", value: $offset, format: .number)
                    .labelsHidden()
                    .multilineTextAlignment(.trailing)
            }
            Button("Add Caption File…", systemImage: "doc.badge.plus") { isChoosingFile = true }
            LabeledContent("Live Translation Delay (seconds)") {
                TextField("Live Translation Delay (seconds)", value: $delay, format: .number, prompt: Text("Automatic"))
                    .labelsHidden()
                    .multilineTextAlignment(.trailing)
            }
            Button("English Captions from Live Transcript", systemImage: "captions.bubble") {
                run { kept(try await session.subtitlesFromTranscript(id: recording.id, delay: delay)) }
            }
            if isDecodable, job == nil || job?.status == "dead" {
                Button(job == nil ? "English Captions with AI" : "Try AI Captions Again", systemImage: "sparkles") {
                    run(generate)
                }
                // OpenAI's API does not give the balance; only its own page shows it.
                if let billing = URL(string: "https://platform.openai.com/settings/organization/billing/overview") {
                    Link("Check the Credit at OpenAI", destination: billing)
                }
            }
        } header: {
            Text("Captions")
        } footer: {
            Text("A caption file (.srt or .vtt) replaces the video's captions in that language. The live transcript costs nothing; AI captions use OpenAI credit.")
        }
    }

    private func description(_ title: LocalizedStringKey, text: Binding<String>, prompt: String) -> some View {
        TextField(title, text: text, prompt: Text(verbatim: prompt.isEmpty ? "00:00 …" : prompt), axis: .vertical)
            .lineLimit(4...14)
    }

    private func languagePicker(_ title: LocalizedStringKey, selection: Binding<String>) -> some View {
        Picker(title, selection: selection) {
            ForEach(Set(["hu", "en", details.language]).sorted(), id: \.self) { code in
                Text(verbatim: Locale.current.localizedString(forLanguageCode: code) ?? code).tag(code)
            }
        }
    }

    /// Runs one action, and says how it went.
    private func run(_ action: @escaping () async throws -> String) {
        isBusy = true
        result = nil
        failure = nil
        Task {
            do { result = try await action() } catch { failure = error.metocastMessage }
            await loadJob()
            isBusy = false
        }
    }

    private func save() async throws -> String {
        try await session.updateRecording(id: recording.id, details: details)
        changed()
        guard isUploaded else { return String(localized: "Saved; it goes to YouTube with the upload.") }
        try await session.updateYouTubeVideo(id: recording.id)
        return String(localized: "Updated on YouTube.")
    }

    private func add(_ file: URL) async throws -> String {
        let isScoped = file.startAccessingSecurityScopedResource()
        defer { if isScoped { file.stopAccessingSecurityScopedResource() } }
        let text = try String(contentsOf: file, encoding: .utf8)
        return kept(try await session.addSubtitles(id: recording.id, language: captionLanguage, text: text, offset: offset))
    }

    private func generate() async throws -> String {
        if let job, job.status == "dead" {
            try await session.retryJob(id: job.id)
        } else {
            try await session.generateCaptions(id: recording.id)
        }
        return String(localized: "AI captions queued.")
    }

    private func kept(_ track: SubtitlesResultRecord) -> String {
        track.sentToYoutube
            ? String(localized: "\(Int(track.captions)) captions sent to YouTube.")
            : String(localized: "\(Int(track.captions)) captions saved; they go up with the video.")
    }

    private func loadJob() async {
        let jobs = (try? await session.queueJobs("captions")) ?? []
        job = jobs.first { $0.recordingId == recording.id && $0.status != "succeeded" }
    }
}

extension RecordingRecord: @retroactive Identifiable {}

extension RecordingRecord {
    /// Whether its YouTube upload has finished, by `uploads` as last pushed.
    func isOnYouTube(_ uploads: [UploadRecord]) -> Bool {
        uploads.contains { $0.platform == "youtube" && $0.state == "completed" }
    }
}
