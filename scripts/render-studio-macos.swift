// SPDX-License-Identifier: Apache-2.0
// Draw the TestBackend cells directly when browser processes cannot be started.
import AppKit
import CoreText
let base = URL(fileURLWithPath: CommandLine.arguments[1])
let regular = NSFont.monospacedSystemFont(ofSize: 32, weight: .regular)
let bold = NSFont.monospacedSystemFont(ofSize: 32, weight: .bold)
var palette = [String: CGColor]()
func color(_ s:String) -> CGColor {
    if let c = palette[s] { return c }
    let v = Int(s.dropFirst(), radix:16)!
    let c = CGColor(srgbRed:CGFloat(v >> 16)/255,green:CGFloat((v >> 8)&255)/255,blue:CGFloat(v&255)/255,alpha:1)
    palette[s] = c
    return c
}
func draw(_ url:URL) throws {
    let cells = try JSONDecoder().decode([[String]].self,from:Data(contentsOf:url))
    precondition(cells.count == 152*42)
    let ctx = CGContext(data:nil,width:3080,height:1552,bitsPerComponent:8,bytesPerRow:0,
                        space:CGColorSpace(name:CGColorSpace.sRGB)!,bitmapInfo:CGImageAlphaInfo.premultipliedLast.rawValue)!
    ctx.setFillColor(color("#0c0e14"))
    ctx.fill(CGRect(x:0,y:0,width:3080,height:1552))
    for (i,c) in cells.enumerated() {
        let x = CGFloat(20 + i%152*20), y = CGFloat(1496 - i/152*36)
        ctx.setFillColor(color(c[1]))
        ctx.fill(CGRect(x:x,y:y,width:20,height:36))
        if c[3]==" " || c[3].isEmpty { continue }
        let font = c[2]=="1" ? bold : regular
        let attr = NSAttributedString(string:c[3],attributes:[.font:font,.foregroundColor:NSColor(cgColor:color(c[0]))!])
        let line = CTLineCreateWithAttributedString(attr)
        let width = CGFloat(CTLineGetTypographicBounds(line,nil,nil,nil))
        ctx.textPosition = CGPoint(x:x+(20-width)/2,y:y+7)
        CTLineDraw(line,ctx)
    }
    let bytes = NSBitmapImageRep(cgImage:ctx.makeImage()!).representation(using:.png,properties:[:])!
    for dir in ["docs/assets","website/assets/screenshots"] {
        try bytes.write(to: URL(fileURLWithPath:dir).appendingPathComponent(url.deletingPathExtension().lastPathComponent+".png"),options:.atomic)
    }
}
for url in try FileManager.default.contentsOfDirectory(at:base,includingPropertiesForKeys:nil) where url.pathExtension=="json" {
    try autoreleasepool { try draw(url) }
}
