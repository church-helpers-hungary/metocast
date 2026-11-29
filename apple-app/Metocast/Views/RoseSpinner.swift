import SwiftUI

/// The app icon's rose, animated. Below 64 points it is a spinner: light runs round the petals while
/// the rose slowly turns. From 64 points it is the splash: the petals fold into the centre and open
/// again in a ripple. The same two motions as Sanctum's `Spinner`, with the same timings.
struct RoseSpinner: View {
    var size: CGFloat = 20

    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    /// The icon's petals, clockwise from the right.
    private static let petals: [Color] = [
        Color(red: 1, green: 0.302, blue: 0.369),
        Color(red: 1, green: 0.624, blue: 0.110),
        Color(red: 1, green: 0.824, blue: 0.247),
        Color(red: 0.239, green: 0.863, blue: 0.518),
        Color(red: 0.133, green: 0.765, blue: 0.941),
        Color(red: 0.545, green: 0.361, blue: 0.965),
    ]

    var body: some View {
        TimelineView(.animation(paused: reduceMotion)) { timeline in
            let time = reduceMotion ? nil : timeline.date.timeIntervalSinceReferenceDate
            Canvas { context, canvas in
                draw(in: &context, side: min(canvas.width, canvas.height), time: time)
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }

    private func draw(in context: inout GraphicsContext, side: CGFloat, time: TimeInterval?) {
        // The icon is drawn on a 1024 grid; the petals sit 150 out from the centre with a 170 radius.
        let unit = side / 1024
        let centre = CGPoint(x: side / 2, y: side / 2)
        let splash = size >= 64

        context.drawLayer { layer in
            layer.blendMode = .screen
            for (index, colour) in Self.petals.enumerated() {
                var distance = 150.0
                var radius = 170.0
                var opacity = 0.85
                var turn = 0.0
                if let time {
                    if splash {
                        let open = Self.bloom(time - 0.08 * Double(index))
                        distance *= open
                        radius *= 0.35 + 0.65 * open
                    } else {
                        turn = time / 7.2 * 2 * .pi
                        let phase = Self.fraction((time - 0.2 * Double(index - 5)) / 1.2)
                        opacity = phase < 0.7 ? 0.95 - 0.8 * phase / 0.7 : 0.15
                    }
                }
                let angle = Double(index) * .pi / 3 + turn
                let point = CGPoint(
                    x: centre.x + cos(angle) * distance * unit,
                    y: centre.y + sin(angle) * distance * unit
                )
                let r = radius * unit
                layer.fill(
                    Path(ellipseIn: CGRect(x: point.x - r, y: point.y - r, width: 2 * r, height: 2 * r)),
                    with: .color(colour.opacity(opacity))
                )
            }
        }

        var dot = 64 * unit
        if splash, let time { dot *= 1.5 - 0.5 * Self.bloom(time) }
        context.fill(
            Path(ellipseIn: CGRect(x: centre.x - dot, y: centre.y - dot, width: 2 * dot, height: 2 * dot)),
            with: .color(.white)
        )
    }

    /// How open the rose is over one 1.8-second breath: shut, eased open by the half, eased shut again.
    private static func bloom(_ time: TimeInterval) -> Double {
        let phase = fraction(time / 1.8)
        let easeOut = { (u: Double) in 1 - pow(1 - u, 3) }
        return phase < 0.5 ? easeOut(phase * 2) : 1 - easeOut((phase - 0.5) * 2)
    }

    private static func fraction(_ value: Double) -> Double { value - value.rounded(.down) }
}

/// Every indeterminate `ProgressView` in the app draws the rose, sized by its control size; one with a
/// known fraction keeps the system's bar.
struct RoseProgressViewStyle: ProgressViewStyle {
    func makeBody(configuration: Configuration) -> some View {
        if configuration.fractionCompleted != nil {
            ProgressView(configuration).progressViewStyle(.linear)
        } else {
            RoseProgress(label: configuration.label)
        }
    }
}

private struct RoseProgress<Label: View>: View {
    let label: Label?

    @Environment(\.controlSize) private var controlSize

    private var size: CGFloat {
        switch controlSize {
        case .mini: 12
        case .small: 16
        case .large: 64
        case .extraLarge: 96
        default: 22
        }
    }

    var body: some View {
        VStack(spacing: 8) {
            RoseSpinner(size: size)
            if let label { label }
        }
        .accessibilityRepresentation {
            if let label { label } else { Text("Loading") }
        }
        .accessibilityAddTraits(.updatesFrequently)
    }
}

/// Shown while the app reconnects to its server or starts its own at launch.
struct RoseSplash: View {
    var body: some View {
        VStack(spacing: 20) {
            RoseSpinner(size: 96)
            Text("Connecting…")
                .font(.headline)
                .foregroundStyle(.secondary)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .accessibilityElement(children: .combine)
    }
}
