import AppKit
import WebKit

// 放在透明网页的下方，不能截走鼠标事件。窗口隐藏后也必须移除，避免复用时露出旧图。
private final class FrozenDesktop: NSView {
    var image: CGImage?
    override func draw(_ dirtyRect: NSRect) {
        guard let image, let context = NSGraphicsContext.current?.cgContext else { return }
        context.interpolationQuality = .none
        context.draw(image, in: bounds)
    }
    override func hitTest(_ point: NSPoint) -> NSView? { nil }
}

@MainActor
@_cdecl("xp_shot_clear")
public func xp_shot_clear(_ window: UnsafeMutableRawPointer) {
    let panel = Unmanaged<NSWindow>.fromOpaque(window).takeUnretainedValue()
    for case let view as FrozenDesktop in panel.contentView?.subviews ?? [] {
        view.image = nil
        view.removeFromSuperview()
    }
}

// provider 接管 Rust 的一份引用，直到 Core Graphics 最后一次读取完毕。
@MainActor
@_cdecl("xp_shot_install")
public func xp_shot_install(_ window: UnsafeMutableRawPointer, _ width: Int, _ height: Int,
                            _ data: UnsafeRawPointer, _ owner: UnsafeMutableRawPointer,
                            _ release: CGDataProviderReleaseDataCallback) -> Bool {
    xp_shot_clear(window)
    let count = width * height * 4
    guard let provider = CGDataProvider(dataInfo: owner, data: data, size: count, releaseData: release) else {
        release(owner, data, count)
        return false
    }
    let panel = Unmanaged<NSWindow>.fromOpaque(window).takeUnretainedValue()
    guard let host = panel.contentView, !host.bounds.isEmpty,
          let web = host.subviews.first(where: { $0 is WKWebView }),
          let space = CGColorSpace(name: CGColorSpace.sRGB),
          let image = CGImage(width: width, height: height, bitsPerComponent: 8, bitsPerPixel: 32,
                              bytesPerRow: width * 4, space: space,
                              bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.noneSkipLast.rawValue),
                              provider: provider, decode: nil, shouldInterpolate: false, intent: .defaultIntent)
    else { return false }
    let view = FrozenDesktop(frame: host.bounds)
    view.autoresizingMask = [.width, .height]
    view.image = image
    host.addSubview(view, positioned: .below, relativeTo: web)
    return true
}

// 只记系统压力等级变化，不读取应用或屏幕内容。
private let pressureMonitor: DispatchSourceMemoryPressure = {
    let source = DispatchSource.makeMemoryPressureSource(eventMask: [.normal, .warning, .critical], queue: .main)
    source.setEventHandler {
        let event = source.data
        pressureLevel = event.contains(.critical) ? 2 : event.contains(.warning) ? 1 : 0
    }
    source.resume()
    return source
}()
private var pressureLevel: Int32 = -1

@_cdecl("xp_shot_pressure")
public func xp_shot_pressure() -> Int32 {
    _ = pressureMonitor
    return pressureLevel
}
