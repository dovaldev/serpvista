import AppKit
let folder = CommandLine.arguments[1]
for n in [16,32,128,256,512] {
 for scale in [1,2] {
    let width = n*scale
    let bitmap = NSBitmapImageRep(bitmapDataPlanes:nil,pixelsWide:width,pixelsHigh:width,bitsPerSample:8,samplesPerPixel:4,hasAlpha:true,isPlanar:false,colorSpaceName:.deviceRGB,bytesPerRow:0,bitsPerPixel:0)!
    let ctx = NSGraphicsContext(bitmapImageRep:bitmap)!
    NSGraphicsContext.current=ctx
    ctx.cgContext.scaleBy(x:CGFloat(width)/100,y:CGFloat(width)/100)
    let shape = NSBezierPath(roundedRect:NSRect(x:7,y:7,width:86,height:86),xRadius:21,yRadius:21)
    NSGradient(starting:NSColor(srgbRed:0.14,green:0.24,blue:0.31,alpha:1),ending:NSColor(srgbRed:0.04,green:0.07,blue:0.12,alpha:1))!.draw(in:shape,angle:270)
    NSColor(srgbRed:0.37,green:0.91,blue:0.77,alpha:1).set()
    let ring=NSBezierPath()
    ring.appendArc(withCenter:NSPoint(x:50,y:50),radius:27,startAngle:78,endAngle:12)
    ring.lineCapStyle = .round
    ring.lineWidth=6
    ring.stroke()
    let sweep=NSBezierPath()
    sweep.move(to:NSPoint(x:50,y:50))
    sweep.line(to:NSPoint(x:73,y:73))
    sweep.lineWidth=6
    sweep.stroke()
    NSBezierPath(ovalIn:NSRect(x:43,y:43,width:14,height:14)).fill()
    ctx.flushGraphics()
    let name="icon_\(n)x\(n)"+(scale==1 ? "" : "@2x")+".png"
    try bitmap.representation(using:.png,properties:[:])!.write(to:URL(fileURLWithPath:folder+"/"+name))
 }
}
