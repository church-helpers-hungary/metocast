import SwiftUI
import Metocast

/// One platform's upload of a recording: how far it is, its link or its error, and Retry when it
/// failed or stopped moving.
struct UploadStatusRow: View {
    let session: MetocastSession
    let recording: RecordingRecord
    let upload: UploadRecord
    @State private var failure: String?

    private var isStalled: Bool {
        session.stalledUploads.contains(MetocastSession.uploadKey(recording.id, upload.platform))
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 3) {
            HStack(spacing: 6) {
                Label(UploadPlatform(rawValue: upload.platform)?.name ?? upload.platform, systemImage: icon)
                    .foregroundStyle(color)
                Text(stateText).foregroundStyle(.secondary)
                Spacer()
                if let link = upload.videoUrl.flatMap(URL.init(string:)), upload.state == "completed" {
                    Link("Watch", destination: link)
                } else if upload.state == "failed" || isStalled {
                    Button(upload.state == "failed" ? "Retry" : "Resume", systemImage: "arrow.clockwise") {
                        Task {
                            do {
                                try await session.resumeUpload(recording, platforms: [upload.platform])
                                failure = nil
                            } catch {
                                failure = error.metocastMessage
                            }
                        }
                    }
                    .buttonStyle(.bordered)
                }
            }
            if upload.state != "completed", upload.totalBytes > 0 {
                ProgressView(value: Double(min(upload.progressBytes, upload.totalBytes)), total: Double(upload.totalBytes))
                    .tint(color)
                Text("\(bytes(upload.progressBytes)) of \(bytes(upload.totalBytes))")
                    .foregroundStyle(.secondary)
                    .monospacedDigit()
            }
            if upload.state == "failed", let error = upload.error {
                Text(error).foregroundStyle(.red).lineLimit(3).textSelection(.enabled)
            }
            if isStalled {
                Text("Nothing sent for 10 minutes.").foregroundStyle(.orange)
            }
            if let failure {
                Label(failure, systemImage: "exclamationmark.triangle").foregroundStyle(.red)
            }
        }
        .font(.caption)
        .controlSize(.small)
        // Says which file and platform a "Retry" or "Watch" among several is for.
        .accessibilityElement(children: .contain)
        .accessibilityLabel("\(recording.fileName), \(UploadPlatform(rawValue: upload.platform)?.name ?? upload.platform)")
    }

    private var stateText: String {
        switch upload.state {
        case "pending": String(localized: "Waiting")
        case "uploading": upload.totalBytes > 0
            ? String(localized: "Uploading · \((Double(upload.progressBytes) / Double(upload.totalBytes)).formatted(.percent.precision(.fractionLength(0))))")
            : String(localized: "Uploading")
        case "paused": String(localized: "Paused")
        case "completed": String(localized: "Done")
        case "failed": String(localized: "Failed")
        default: upload.state
        }
    }

    private var icon: String {
        switch upload.state {
        case "completed": "checkmark.circle"
        case "failed": "exclamationmark.triangle"
        case "paused": "pause.circle"
        default: isStalled ? "exclamationmark.arrow.circlepath" : "arrow.up.circle"
        }
    }

    private var color: Color {
        switch upload.state {
        case "completed": .green
        case "failed": .red
        default: isStalled ? .orange : .accentColor
        }
    }

    private func bytes(_ count: Int64) -> String {
        ByteCountFormatter.string(fromByteCount: count, countStyle: .file)
    }
}

/// Recordings and every platform each is going to, with its event.
struct UploadsList: View {
    let session: MetocastSession
    let recordings: [RecordingRecord]

    var body: some View {
        ForEach(recordings, id: \.id) { recording in
            VStack(alignment: .leading, spacing: 6) {
                Text(recording.fileName).lineLimit(1).truncationMode(.middle)
                if let event = recording.eventTitle, !event.isEmpty {
                    Text(event).font(.caption).foregroundStyle(.secondary)
                }
                ForEach(session.uploads(of: recording), id: \.platform) { upload in
                    UploadStatusRow(session: session, recording: recording, upload: upload)
                }
            }
        }
    }
}

/// In the toolbar while any upload is queued, running or failed: a ring for the one running, and
/// the list on click.
struct UploadsButton: View {
    let session: MetocastSession
    @State private var isShowing = false

    private var running: UploadRecord? {
        session.activeUploads.lazy.flatMap(\.uploads).first { $0.state == "uploading" && $0.totalBytes > 0 }
    }

    private var hasProblem: Bool {
        !session.stalledUploads.isEmpty || session.activeUploads.contains { $0.uploads.contains { $0.state == "failed" } }
    }

    var body: some View {
        Button {
            isShowing.toggle()
        } label: {
            if hasProblem {
                Image(systemName: "exclamationmark.icloud").foregroundStyle(.red)
            } else if let running {
                ProgressView(value: Double(min(running.progressBytes, running.totalBytes)), total: Double(running.totalBytes))
                    .progressViewStyle(.circular)
            } else {
                Image(systemName: "icloud.and.arrow.up")
            }
        }
        .help("Uploads")
        .accessibilityLabel("Uploads")
        .accessibilityValue(hasProblem ? String(localized: "Needs attention") : running.map {
            (Double($0.progressBytes) / Double($0.totalBytes)).formatted(.percent.precision(.fractionLength(0)))
        } ?? String(localized: "Waiting"))
        .popover(isPresented: $isShowing, arrowEdge: .bottom) {
            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    UploadsList(session: session, recordings: session.activeUploads)
                }
                .padding(14)
            }
            .frame(width: 360)
            .frame(maxHeight: 480)
        }
    }
}
