import AppKit
let folder = CommandLine.arguments[1]
for n in [16,32,128,256,512] {
 for scale in [1,2] {
    let width = n*scale
    let bitmap = NSBitmapImageRep(bitmapDataPlanes:nil,pixelsWide:width,pixelsHigh:width,bitsPerSample:8,samplesPerPixel:4,hasAlpha:true,isPlanar:false,colorSpaceName:.deviceRGB,bytesPerRow:0,bitsPerPixel:0)!
    let ctx = NSGraphicsContext(bitmapImageRep:bitmap)!
    NSGraphicsContext.current=ctx
    ctx.cgContext.scaleBy(x:CGFloat(width)/100,y:CGFloat(width)/100)
    let shape = NSBezierPath(roundedRect:NSRect(x:6,y:6,width:88,height:88),xRadius:21,yRadius:21)
    func color(_ r:CGFloat,_ g:CGFloat,_ b:CGFloat)->NSColor {
        NSColor(srgbRed:r,green:g,blue:b,alpha:1)
    }
    NSGradient(starting:color(0.11,0.93,0.77),ending:color(0.04,0.24,0.92))!.draw(in:shape,angle:305)
    // An S-shaped trend line ending in a rising arrow.
    let mark=NSBezierPath()
    mark.move(to:NSPoint(x:28,y:29))
    mark.line(to:NSPoint(x:56,y:29))
    mark.curve(to:NSPoint(x:56,y:49),controlPoint1:NSPoint(x:70,y:29),controlPoint2:NSPoint(x:70,y:49))
    mark.line(to:NSPoint(x:40,y:49))
    mark.curve(to:NSPoint(x:40,y:69),controlPoint1:NSPoint(x:26,y:49),controlPoint2:NSPoint(x:26,y:69))
    mark.line(to:NSPoint(x:71,y:69))
    mark.move(to:NSPoint(x:61,y:79))
    mark.line(to:NSPoint(x:72,y:69))
    mark.line(to:NSPoint(x:61,y:59))
    mark.lineJoinStyle = .round
    mark.lineCapStyle = .round
    mark.lineWidth=8
    NSColor.white.set()
    mark.stroke()
    ctx.flushGraphics()
    let name="icon_\(n)x\(n)"+(scale==1 ? "" : "@2x")+".png"
    try bitmap.representation(using:.png,properties:[:])!.write(to:URL(fileURLWithPath:folder+"/"+name))
 }
}
