// Draws the icon of both apps: Forge's diamond, white on black, as the apps
// draw it where they're empty (`ForgeUI/Entry/Alone.swift`).
//
//   swift apps/mac/scripts/icon.swift     from the top of the repository
//
// What it writes is in Git, so it's run only to change it.

import AppKit

/// `grid` is the square the whole icon stands in. A Mac's icon keeps a margin
/// around its plate and rounds it itself; iOS does both.
func icon(_ side: Int, isMac: Bool) -> Data {
    let space = CGColorSpace(name: CGColorSpace.sRGB)!
    let alpha: CGImageAlphaInfo = isMac ? .premultipliedLast : .noneSkipLast
    let context = CGContext(
        data: nil, width: side, height: side, bitsPerComponent: 8, bytesPerRow: 0, space: space,
        bitmapInfo: alpha.rawValue)!
    context.scaleBy(x: CGFloat(side) / 1024, y: CGFloat(side) / 1024)
    let plate = isMac ? CGRect(x: 100, y: 100, width: 824, height: 824)
        : CGRect(x: 0, y: 0, width: 1024, height: 1024)
    let radius: CGFloat = isMac ? 185 : 0
    context.addPath(CGPath(roundedRect: plate, cornerWidth: radius, cornerHeight: radius, transform: nil))
    context.clip()
    // Black with a little light from above, so that its edge shows on black.
    let ground = CGGradient(
        colorsSpace: space,
        colors: [
            CGColor(srgbRed: 0.149, green: 0.157, blue: 0.176, alpha: 1),
            CGColor(srgbRed: 0.02, green: 0.02, blue: 0.024, alpha: 1),
        ] as CFArray, locations: [0, 1])!
    context.drawLinearGradient(
        ground, start: CGPoint(x: 512, y: plate.maxY), end: CGPoint(x: 512, y: plate.minY), options: [])
    context.translateBy(x: 512, y: 512)
    context.rotate(by: .pi / 4)
    let half = plate.width * 0.17
    // The corner is to the side as 3 is to 24 in the app.
    let diamond = CGPath(
        roundedRect: CGRect(x: -half, y: -half, width: half * 2, height: half * 2),
        cornerWidth: half / 4, cornerHeight: half / 4, transform: nil)
    context.addPath(diamond)
    context.setFillColor(CGColor(srgbRed: 1, green: 1, blue: 1, alpha: 1))
    context.fillPath()
    return NSBitmapImageRep(cgImage: context.makeImage()!).representation(using: .png, properties: [:])!
}

func write(_ data: Data, _ path: String) throws { try data.write(to: URL(filePath: path)) }

let mac = "apps/mac/App/Assets.xcassets/AppIcon.appiconset"
var images: [[String: String]] = []
for points in [16, 32, 128, 256, 512] {
    for scale in [1, 2] {
        let name = "icon-\(points)@\(scale)x.png"
        try write(icon(points * scale, isMac: true), "\(mac)/\(name)")
        images.append([
            "idiom": "mac", "size": "\(points)x\(points)", "scale": "\(scale)x", "filename": name,
        ])
    }
}
let contents: [String: Any] = ["images": images, "info": ["author": "xcode", "version": 1]]
try write(
    JSONSerialization.data(withJSONObject: contents, options: [.prettyPrinted, .sortedKeys]),
    "\(mac)/Contents.json")
try write(icon(1024, isMac: false), "apps/ios/App/Assets.xcassets/AppIcon.appiconset/icon.png")
