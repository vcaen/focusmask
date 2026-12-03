// Draws the focusmask app icon: a page of text, dimmed except one rounded line band with a soft glow.
// Run from the repository root: swift icon/make-icon.swift (writes icon/icon.png and icon/AppIcon.icns).
import AppKit

let size = 1024
let rep = NSBitmapImageRep(
    bitmapDataPlanes: nil, pixelsWide: size, pixelsHigh: size, bitsPerSample: 8, samplesPerPixel: 4,
    hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
let ctx = NSGraphicsContext.current!.cgContext

func gray(_ w: CGFloat, _ a: CGFloat = 1) -> CGColor { CGColor(gray: w, alpha: a) }

// macOS icon grid: an 824 pt rounded square centered in 1024.
let tile = CGRect(x: 100, y: 100, width: 824, height: 824)
let tilePath = CGPath(roundedRect: tile, cornerWidth: 185, cornerHeight: 185, transform: nil)
let hole = CGRect(x: 150, y: 436, width: 724, height: 152)
let holePath = CGPath(roundedRect: hole, cornerWidth: 34, cornerHeight: 34, transform: nil)
let dimmed = CGMutablePath()
dimmed.addRect(tile)
dimmed.addPath(holePath)

// Tile with a drop shadow.
ctx.saveGState()
ctx.setShadow(offset: CGSize(width: 0, height: -12), blur: 28, color: gray(0, 0.35))
ctx.addPath(tilePath)
ctx.setFillColor(gray(0.96))
ctx.fillPath()
ctx.restoreGState()

ctx.saveGState()
ctx.addPath(tilePath)
ctx.clip()

// Lines of text on the page.
let widths: [CGFloat] = [560, 620, 480, 600, 640, 520, 590, 450, 610, 540]
for (i, w) in widths.enumerated() {
    let y = 790 - CGFloat(i) * 64
    let line = CGPath(roundedRect: CGRect(x: 190, y: y, width: w, height: 24), cornerWidth: 12, cornerHeight: 12, transform: nil)
    ctx.addPath(line)
}
ctx.setFillColor(gray(0.28))
ctx.fillPath()

// Dark mask with the hole.
ctx.addPath(dimmed)
ctx.setFillColor(gray(0.05, 0.78))
ctx.fillPath(using: .evenOdd)

// Glow around the hole, on the mask only.
ctx.saveGState()
ctx.addPath(dimmed)
ctx.clip(using: .evenOdd)
ctx.setShadow(offset: .zero, blur: 46, color: gray(1, 0.55))
ctx.addPath(holePath)
ctx.setFillColor(gray(1, 1))
ctx.fillPath()
ctx.restoreGState()

// Inner shadow inside the hole, so it looks punched through.
ctx.saveGState()
ctx.addPath(holePath)
ctx.clip()
ctx.setShadow(offset: CGSize(width: 0, height: -6), blur: 16, color: gray(0, 0.6))
ctx.addPath(dimmed)
ctx.setFillColor(gray(0, 1))
ctx.fillPath(using: .evenOdd)
ctx.restoreGState()

ctx.restoreGState()
NSGraphicsContext.current = nil

let png = rep.representation(using: .png, properties: [:])!
try! png.write(to: URL(fileURLWithPath: "icon/icon.png"))

// Build the .icns from the standard icon set sizes.
let set = URL(fileURLWithPath: NSTemporaryDirectory()).appendingPathComponent("AppIcon.iconset")
try? FileManager.default.removeItem(at: set)
try! FileManager.default.createDirectory(at: set, withIntermediateDirectories: true)
func run(_ tool: String, _ args: [String]) {
    let p = Process()
    p.executableURL = URL(fileURLWithPath: tool)
    p.arguments = args
    p.standardOutput = FileHandle.nullDevice
    try! p.run()
    p.waitUntilExit()
}
for s in [16, 32, 128, 256, 512] {
    for scale in [1, 2] {
        let name = scale == 1 ? "icon_\(s)x\(s).png" : "icon_\(s)x\(s)@2x.png"
        let px = String(s * scale)
        run("/usr/bin/sips", ["-z", px, px, "icon/icon.png", "--out", set.appendingPathComponent(name).path])
    }
}
run("/usr/bin/iconutil", ["-c", "icns", set.path, "-o", "icon/AppIcon.icns"])
