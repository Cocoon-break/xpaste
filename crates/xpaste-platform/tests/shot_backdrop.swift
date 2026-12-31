// macOS 上用 swiftc 将此文件和 swift/shot.swift 一起编译运行。只用合成色块，不显示窗口。
import AppKit
import WebKit

private let releases = DispatchGroup()

private func freePixels(_ owner: UnsafeMutableRawPointer?, _ bytes: UnsafeRawPointer, _ size: Int) {
    owner!.deallocate()
    releases.leave()
}

@main struct ShotBackdropTest {
    @MainActor static func main() {
        _ = NSApplication.shared
        let bounds = NSRect(x: 0, y: 0, width: 160, height: 120)
        let panel = NSPanel(contentRect: bounds, styleMask: [.borderless, .nonactivatingPanel],
                            backing: .buffered, defer: false)
        let host = panel.contentView!
        let ptr = Unmanaged.passUnretained(panel).toOpaque()
        func install() -> Bool {
            let bytes = UnsafeMutableRawPointer.allocate(byteCount: 320 * 240 * 4, alignment: 4)
            let colors = bytes.bindMemory(to: UInt32.self, capacity: 320 * 240)
            colors.initialize(repeating: 0xff0000ff, count: 320 * 120)
            colors.advanced(by: 320 * 120).initialize(repeating: 0xffff0000, count: 320 * 120)
            releases.enter()
            return xp_shot_install(ptr, 320, 240, bytes, bytes, freePixels)
        }
        // 找不到 WebView 时必须回退，同时归还 provider 的引用。
        precondition(!install())
        let web = WKWebView(frame: bounds)
        host.addSubview(web)
        for _ in 0..<100 {
            autoreleasepool {
                precondition(install())
                precondition(host.subviews.count == 2 && host.subviews.last === web)
                let view = host.subviews.first!
                precondition(view.hitTest(NSPoint(x: 20, y: 20)) == nil)
                // 直接检查 sRGB 上下文，不经过显示器色彩描述文件转换。
                let cg = CGContext(data: nil, width: 160, height: 120, bitsPerComponent: 8,
                                   bytesPerRow: 640, space: CGColorSpace(name: CGColorSpace.sRGB)!,
                                   bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
                view.displayIgnoringOpacity(bounds, in: NSGraphicsContext(cgContext: cg, flipped: false))
                let output = cg.data!.assumingMemoryBound(to: UInt32.self)
                precondition(output[0] == 0xff0000ff && output[160 * 120 - 1] == 0xffff0000)
                xp_shot_clear(ptr)
                precondition(host.subviews.count == 1 && host.subviews.first === web)
            }
        }
        let deadline = Date().addingTimeInterval(2)
        while releases.wait(timeout: .now()) != .success {
            precondition(Date() < deadline)
            RunLoop.main.run(until: Date().addingTimeInterval(0.01))
        }
        print("100 次原生底图显示、移除、颜色、方向及引用释放验证通过")
    }
}
