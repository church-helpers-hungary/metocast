import SwiftUI
import UniformTypeIdentifiers
import Metocast

/// How an event's image looks; the raw values are the server's.
enum EventImageStyle: String, CaseIterable {
    case standard = "default"
    case panelDark = "panel-dark"
    case panelLight = "panel-light"
    case plainLight = "plain-light"
    case plainDark = "plain-dark"

    var title: LocalizedStringKey {
        switch self {
        case .standard: "As in Settings"
        case .panelDark: "Panel, Dark"
        case .panelLight: "Panel, Light"
        case .plainLight: "Plain, Light"
        case .plainDark: "Plain, Dark"
        }
    }
}

/// The event's image as the server draws it, redrawn once typing pauses, with a menu to save it.
struct EventImagePreview: View {
    let session: MetocastSession
    let image: EventImageRecord
    @State private var jpeg: Data?
    @State private var failure: String?
    @State private var export: EventImageFile?
    @State private var isExporting = false

    @ViewBuilder
    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            ZStack {
                Rectangle().fill(.quaternary)
                if let jpeg, let picture = PlatformImage(data: jpeg) {
                    Image(platformImage: picture).resizable().scaledToFit()
                        .accessibilityLabel("Event image")
                } else if failure == nil {
                    ProgressView()
                }
            }
            .aspectRatio(16 / 9, contentMode: .fit)
            .clipShape(.rect(cornerRadius: 8))
            // A light image needs an edge on a light form.
            .overlay { RoundedRectangle(cornerRadius: 8).strokeBorder(.quaternary) }
            .frame(maxWidth: 560)
            if let failure {
                Label(failure, systemImage: "exclamationmark.triangle")
                    .font(.footnote)
                    .foregroundStyle(.red)
            }
        }
        .fileExporter(
            isPresented: Binding(get: { export != nil }, set: { if !$0 { export = nil } }),
            document: export,
            contentType: export?.type ?? .jpeg,
            defaultFilename: export?.name
        ) { result in
            if case .failure(let error) = result { failure = error.localizedDescription }
        }
        .task(id: image) {
            do {
                // The first picture comes at once; a newer edit cancels the wait.
                if jpeg != nil { try await Task.sleep(for: .milliseconds(400)) }
                let picture = try await session.eventImage(image)
                // A request that a newer edit replaced still answers, and may do so last.
                try Task.checkCancellation()
                jpeg = picture
                failure = nil
            } catch {
                if !Task.isCancelled { failure = error.metocastMessage }
            }
        }
        // A form row of its own.
        LabeledContent("Save Image") {
            Menu("Save As…") {
                Button("JPEG") { Task { await save(width: 1280) } }
                Button("JPEG, 8K") { Task { await save(width: 7680) } }
                Button("SVG") { Task { await save(svg: true) } }
            }
            .fixedSize()
            .disabled(isExporting)
        }
    }

    private func save(width: UInt32 = 1280, svg: Bool = false) async {
        isExporting = true
        defer { isExporting = false }
        do {
            let data = try await session.eventImage(image, width: width, svg: svg)
            let name = image.title.replacing("/", with: "-").replacing(":", with: "-")
            export = EventImageFile(data: data, name: name, type: svg ? .svg : .jpeg)
            failure = nil
        } catch {
            failure = error.metocastMessage
        }
    }
}

/// The image in an event's form: the preview, its style, and whether YouTube gets it.
struct EventImageSection: View {
    let session: MetocastSession
    let image: EventImageRecord
    @Binding var style: String
    @Binding var sendsToYouTube: Bool
    /// Why YouTube doesn't have it, from the last time it was sent.
    var notSent: String?

    var body: some View {
        Section {
            EventImagePreview(session: session, image: image)
            Picker("Style", selection: $style) {
                ForEach(EventImageStyle.allCases, id: \.rawValue) { Text($0.title).tag($0.rawValue) }
            }
            Toggle("Use as YouTube Thumbnail", isOn: $sendsToYouTube)
        } header: {
            Text("Event Image")
        } footer: {
            if let notSent, sendsToYouTube {
                Text("YouTube doesn't have this image: \(ServerCode.text(notSent))").foregroundStyle(.orange)
            } else {
                Text("Sent when the event is scheduled, and again when the image changes. Turn it off to keep a thumbnail made in YouTube Studio.")
            }
        }
    }
}

/// A picture handed to the system's save panel.
private struct EventImageFile: FileDocument {
    static var readableContentTypes: [UTType] { [.jpeg, .svg] }
    var data: Data
    var name = "event"
    var type = UTType.jpeg

    init(data: Data, name: String, type: UTType) {
        self.data = data
        self.name = name
        self.type = type
    }

    init(configuration: ReadConfiguration) {
        data = configuration.file.regularFileContents ?? Data()
    }

    func fileWrapper(configuration: WriteConfiguration) -> FileWrapper {
        FileWrapper(regularFileWithContents: data)
    }
}
