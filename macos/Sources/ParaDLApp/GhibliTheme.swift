import SwiftUI

enum GhibliPalette {
    // Lush Ghibli twilight sky & deep cedar-forest palette (easy on the eyes, zero glaring white)
    static let skyTop = Color(red: 0.106, green: 0.157, blue: 0.220)     // #1B2838 twilight indigo
    static let skyMid = Color(red: 0.133, green: 0.212, blue: 0.231)     // #22363B misty pine
    static let meadow = Color(red: 0.114, green: 0.188, blue: 0.157)     // #1D3028 deep cedar meadow
    static let hillBack = Color(red: 0.141, green: 0.239, blue: 0.200)   // #243D33
    static let hillFront = Color(red: 0.176, green: 0.302, blue: 0.243)  // #2D4D3E

    static let paper = Color(red: 0.102, green: 0.157, blue: 0.137)      // #1A2823 dark moss card
    static let sidebarBg = Color(red: 0.086, green: 0.133, blue: 0.118)  // #16221E deep forest sidebar
    static let mist = Color(red: 0.145, green: 0.220, blue: 0.192)       // #253831 elevated pill
    static let border = Color(red: 0.220, green: 0.329, blue: 0.282)     // #385448 moss hairline

    static let forestInk = Color(red: 0.929, green: 0.949, blue: 0.918)  // #EDF2EA warm parchment
    static let mutedSage = Color(red: 0.608, green: 0.710, blue: 0.659)  // #9BB5A8 soft sage
    static let cedar = Color(red: 0.322, green: 0.718, blue: 0.533)      // #52B788 meadow emerald
    static let cedarDeep = Color(red: 0.176, green: 0.416, blue: 0.310)  // #2D6A4F
    static let leaf = Color(red: 0.455, green: 0.776, blue: 0.616)       // #74C69D sunlit leaf
    static let leafSoft = Color(red: 0.847, green: 0.953, blue: 0.863)   // #D8F3DC

    static let amber = Color(red: 0.914, green: 0.659, blue: 0.298)      // #E9A84C lantern amber
    static let terracotta = Color(red: 0.937, green: 0.412, blue: 0.380) // #EF6961 warm coral
}

/// Twilight Ghibli sky, drifting mist clouds, warm lantern glow, and rolling forest hills.
struct GhibliSkyBackdrop: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        TimelineView(.animation(paused: reduceMotion)) { context in
            let elapsed = reduceMotion ? 0.0 : context.date.timeIntervalSinceReferenceDate
            let driftPhase = CGFloat((elapsed / 54.0).truncatingRemainder(dividingBy: 1.0))

            GeometryReader { geo in
                ZStack(alignment: .bottom) {
                    LinearGradient(
                        colors: [GhibliPalette.skyTop, GhibliPalette.skyMid, GhibliPalette.meadow],
                        startPoint: .top,
                        endPoint: .bottom
                    )

                    // Warm lantern / moonlit horizon glow
                    Circle()
                        .fill(
                            RadialGradient(
                                colors: [
                                    GhibliPalette.amber.opacity(0.22),
                                    GhibliPalette.amber.opacity(0.0)
                                ],
                                center: .center,
                                startRadius: 10,
                                endRadius: 180
                            )
                        )
                        .frame(width: 360, height: 360)
                        .position(x: geo.size.width - 130, y: 70)

                    // Drifting twilight clouds
                    GhibliCloudShape()
                        .fill(Color.white.opacity(0.08))
                        .frame(width: 210, height: 58)
                        .position(
                            x: reduceMotion ? geo.size.width * 0.25 : ((driftPhase * (geo.size.width + 260)) - 130),
                            y: 72
                        )

                    GhibliCloudShape()
                        .fill(Color.white.opacity(0.06))
                        .frame(width: 155, height: 44)
                        .position(
                            x: reduceMotion ? geo.size.width * 0.68 : ((((driftPhase + 0.45).truncatingRemainder(dividingBy: 1.0)) * (geo.size.width + 220)) - 110),
                            y: 128
                        )

                    // Rolling cedar hills
                    GhibliHillShape(crestOffset: 0.35)
                        .fill(GhibliPalette.hillBack.opacity(0.85))
                        .frame(height: 120)

                    GhibliHillShape(crestOffset: 0.65)
                        .fill(GhibliPalette.hillFront.opacity(0.75))
                        .frame(height: 78)
                }
            }
            .ignoresSafeArea()
        }
    }
}

struct GhibliCloudShape: Shape {
    func path(in rect: CGRect) -> Path {
        var p = Path()
        let w = rect.width
        let h = rect.height
        p.move(to: CGPoint(x: w * 0.1, y: h * 0.85))
        p.addLine(to: CGPoint(x: w * 0.9, y: h * 0.85))
        p.addCurve(
            to: CGPoint(x: w * 0.78, y: h * 0.35),
            control1: CGPoint(x: w * 0.98, y: h * 0.85),
            control2: CGPoint(x: w * 0.96, y: h * 0.38)
        )
        p.addCurve(
            to: CGPoint(x: w * 0.48, y: h * 0.22),
            control1: CGPoint(x: w * 0.74, y: h * 0.08),
            control2: CGPoint(x: w * 0.54, y: h * 0.05)
        )
        p.addCurve(
            to: CGPoint(x: w * 0.22, y: h * 0.45),
            control1: CGPoint(x: w * 0.36, y: h * 0.14),
            control2: CGPoint(x: w * 0.24, y: h * 0.26)
        )
        p.addCurve(
            to: CGPoint(x: w * 0.1, y: h * 0.85),
            control1: CGPoint(x: w * 0.06, y: h * 0.46),
            control2: CGPoint(x: w * 0.02, y: h * 0.85)
        )
        p.closeSubpath()
        return p
    }
}

struct GhibliHillShape: Shape {
    let crestOffset: CGFloat

    func path(in rect: CGRect) -> Path {
        var p = Path()
        let w = rect.width
        let h = rect.height
        p.move(to: CGPoint(x: 0, y: h * 0.55))
        p.addCurve(
            to: CGPoint(x: w, y: h * 0.38),
            control1: CGPoint(x: w * crestOffset, y: -h * 0.15),
            control2: CGPoint(x: w * (1 - crestOffset * 0.4), y: h * 0.85)
        )
        p.addLine(to: CGPoint(x: w, y: h))
        p.addLine(to: CGPoint(x: 0, y: h))
        p.closeSubpath()
        return p
    }
}

/// Botanical logo mark loaded from the bundled `paradl-logo.png` asset.
struct GhibliBrandEmblem: View {
    var size: CGFloat = 28

    var body: some View {
        Group {
            if let img = loadBrandLogo() {
                Image(nsImage: img)
                    .resizable()
                    .interpolation(.high)
                    .aspectRatio(contentMode: .fill)
                    .frame(width: size, height: size)
                    .clipShape(RoundedRectangle(cornerRadius: size * 0.24, style: .continuous))
                    .overlay(
                        RoundedRectangle(cornerRadius: size * 0.24, style: .continuous)
                            .stroke(GhibliPalette.cedar.opacity(0.45), lineWidth: 0.75)
                    )
            } else {
                ZStack {
                    RoundedRectangle(cornerRadius: size * 0.24, style: .continuous)
                        .fill(GhibliPalette.cedarDeep)
                        .frame(width: size, height: size)
                    Image(systemName: "leaf.fill")
                        .font(.system(size: size * 0.48, weight: .semibold))
                        .foregroundStyle(GhibliPalette.leafSoft)
                }
            }
        }
    }
}

func loadBrandLogo() -> NSImage? {
    if let url = Bundle.main.url(forResource: "paradl-logo", withExtension: "png"),
       let img = NSImage(contentsOf: url)
    {
        return img
    }
    let devPath = "/Users/tawsifx/paradl/site/assets/paradl-logo.png"
    if FileManager.default.fileExists(atPath: devPath) {
        return NSImage(contentsOfFile: devPath)
    }
    return nil
}

/// 16-channel segmented progress bar inspired by paraDL's multi-stream engine.
struct SixteenChannelMeter: View {
    let fraction: Double
    let isActive: Bool

    var body: some View {
        HStack(spacing: 2) {
            let lit = Int((fraction * 16.0).rounded())
            ForEach(0..<16, id: \.self) { idx in
                RoundedRectangle(cornerRadius: 2, style: .continuous)
                    .fill(cellColor(idx: idx, lit: lit))
                    .frame(height: 10)
            }
        }
        .padding(3)
        .background(GhibliPalette.sidebarBg.opacity(0.95))
        .clipShape(RoundedRectangle(cornerRadius: 5, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 5, style: .continuous)
                .stroke(GhibliPalette.border, lineWidth: 0.75)
        )
    }

    private func cellColor(idx: Int, lit: Int) -> Color {
        if idx < lit {
            return GhibliPalette.cedar
        }
        if idx == lit && isActive && fraction < 1.0 {
            return GhibliPalette.amber
        }
        return GhibliPalette.border.opacity(0.45)
    }
}
