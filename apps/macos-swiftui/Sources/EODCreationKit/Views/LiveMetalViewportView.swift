import Darwin
import IOSurface
import Metal
import MetalKit
import SwiftUI

/// ledger: WF2-VIEW-01
/// Zero-copy `IOSurface` Metal + `EODF` mmap live viewport host with 60 FPS 3D overlay pass
/// and focus-scoped keyboard/mouse/trackpad input.
struct LiveMetalViewportView: NSViewRepresentable {
    let iosurfaceId: UInt32?
    let frameStreamPath: String?
    let connected: Bool
    let isDriveMode: Bool
    let sceneRevision: Int
    let cameraSyncToken: Int
    let syncedCameraPose: FreecamPose
    /// Width to height of the game camera.
    let cameraAspect: Float
    let buildOverlay: (FreecamPose, Float) -> OverlayFrame
    let onOverlayFrame: (OverlayFrame) -> Void
    let callbacks: InteractiveMetalView.Callbacks
    let onPictureScale: (SIMD2<Float>) -> Void

    func makeCoordinator() -> MetalViewportCoordinator {
        MetalViewportCoordinator()
    }

    func makeNSView(context: Context) -> InteractiveMetalView {
        let view = InteractiveMetalView()
        view.device = MTLCreateSystemDefaultDevice()
        view.colorPixelFormat = .bgra8Unorm
        view.clearColor = MTLClearColor(red: 0.08, green: 0.09, blue: 0.11, alpha: 1.0)
        view.preferredFramesPerSecond = 120
        view.enableSetNeedsDisplay = false
        view.isPaused = false
        view.delegate = context.coordinator
        view.callbacks = callbacks
        view.cameraPose = syncedCameraPose
        context.coordinator.configure(device: view.device)
        context.coordinator.lastCameraSyncToken = cameraSyncToken
        context.coordinator.update(
            iosurfaceId: iosurfaceId,
            frameStreamPath: frameStreamPath,
            isDriveMode: isDriveMode,
            cameraAspect: cameraAspect,
            sceneRevision: sceneRevision,
            buildOverlay: buildOverlay,
            onOverlayFrame: onOverlayFrame,
            onPictureScale: onPictureScale
        )
        return view
    }

    func updateNSView(_ nsView: InteractiveMetalView, context: Context) {
        nsView.callbacks = callbacks
        if context.coordinator.lastCameraSyncToken != cameraSyncToken {
            context.coordinator.lastCameraSyncToken = cameraSyncToken
            nsView.cameraPose = syncedCameraPose
        }
        context.coordinator.update(
            iosurfaceId: iosurfaceId,
            frameStreamPath: frameStreamPath,
            isDriveMode: isDriveMode,
            cameraAspect: cameraAspect,
            sceneRevision: sceneRevision,
            buildOverlay: buildOverlay,
            onOverlayFrame: onOverlayFrame,
            onPictureScale: onPictureScale
        )
    }
}

private struct OverlayVertex {
    var pos: SIMD2<Float>
    var color: SIMD4<Float>
}

@MainActor
final class MetalViewportCoordinator: NSObject, MTKViewDelegate {
    private var device: MTLDevice?
    private var commandQueue: MTLCommandQueue?
    private var blitPipeline: MTLRenderPipelineState?
    private var overlayPipeline: MTLRenderPipelineState?
    private var samplerState: MTLSamplerState?

    private var iosurfaceId: UInt32?
    private var frameStreamPath: String?
    nonisolated(unsafe) private var mappedFd: Int32 = -1
    nonisolated(unsafe) private var mappedPtr: UnsafeMutableRawPointer?
    nonisolated(unsafe) private var mappedSize: Int = 0
    private var lastSequence: UInt64 = 0
    private var liveTexture: MTLTexture?
    private var texWidth: Int = 0
    private var texHeight: Int = 0
    private var stagingBuffer: [UInt8] = []
    private var overlayVertices: [OverlayVertex] = []
    private var isDriveMode: Bool = false
    private var sceneRevision: Int = -1
    private var lastOverlayPose: FreecamPose?
    private var lastOverlayRev: Int = -1
    private var lastOverlayAspect: Float = 0
    private var lastOverlayLabels: [OverlayLabel] = []
    private var lastForgeTargetId: UInt64?
    var lastCameraSyncToken: Int = -1
    private var buildOverlay: ((FreecamPose, Float) -> OverlayFrame)?
    private var onOverlayFrame: ((OverlayFrame) -> Void)?
    private var lastFrameTime: CFAbsoluteTime = CFAbsoluteTimeGetCurrent()
    private var cameraAspect: Float = 16.0 / 9.0
    private var pictureScale = SIMD2<Float>(1, 1)
    private var overlayBuffer: MTLBuffer?
    private var onPictureScale: ((SIMD2<Float>) -> Void)?

    private static let shaderSource = """
    #include <metal_stdlib>
    using namespace metal;
    struct VOut { float4 pos [[position]]; float2 uv; };
    vertex VOut v_main(uint vid [[vertex_id]], constant float2 &scale [[buffer(0)]]) {
        constexpr float2 p[4] = { {-1,-1}, {1,-1}, {-1,1}, {1,1} };
        constexpr float2 t[4] = { {0,1}, {1,1}, {0,0}, {1,0} };
        VOut o;
        o.pos = float4(p[vid] * scale, 0.0, 1.0);
        o.uv = t[vid];
        return o;
    }
    fragment float4 f_main(VOut in [[stage_in]], texture2d<float> tex [[texture(0)]], sampler s [[sampler(0)]]) {
        return tex.sample(s, in.uv);
    }
    struct LineVIn { float2 pos; float4 color; };
    struct LineVOut { float4 pos [[position]]; float4 color; };
    vertex LineVOut v_line(const device LineVIn *verts [[buffer(0)]], uint vid [[vertex_id]]) {
        LineVOut o;
        o.pos = float4(verts[vid].pos, 0.0, 1.0);
        o.color = verts[vid].color;
        return o;
    }
    fragment float4 f_line(LineVOut in [[stage_in]]) {
        return in.color;
    }
    """

    deinit {
        unmapStream()
    }

    func configure(device: MTLDevice?) {
        guard let device else { return }
        self.device = device
        self.commandQueue = device.makeCommandQueue()

        if let lib = try? device.makeLibrary(source: Self.shaderSource, options: nil) {
            if let vf = lib.makeFunction(name: "v_main"),
               let ff = lib.makeFunction(name: "f_main") {
                let desc = MTLRenderPipelineDescriptor()
                desc.vertexFunction = vf
                desc.fragmentFunction = ff
                desc.colorAttachments[0].pixelFormat = .bgra8Unorm
                self.blitPipeline = try? device.makeRenderPipelineState(descriptor: desc)
            }
            if let lvf = lib.makeFunction(name: "v_line"),
               let lff = lib.makeFunction(name: "f_line") {
                let desc = MTLRenderPipelineDescriptor()
                desc.vertexFunction = lvf
                desc.fragmentFunction = lff
                let att = desc.colorAttachments[0]!
                att.pixelFormat = .bgra8Unorm
                att.isBlendingEnabled = true
                att.rgbBlendOperation = .add
                att.alphaBlendOperation = .add
                att.sourceRGBBlendFactor = .sourceAlpha
                att.destinationRGBBlendFactor = .oneMinusSourceAlpha
                att.sourceAlphaBlendFactor = .one
                att.destinationAlphaBlendFactor = .oneMinusSourceAlpha
                self.overlayPipeline = try? device.makeRenderPipelineState(descriptor: desc)
            }
        }
        let sdesc = MTLSamplerDescriptor()
        sdesc.minFilter = .linear
        sdesc.magFilter = .linear
        self.samplerState = device.makeSamplerState(descriptor: sdesc)
    }

    func update(
        iosurfaceId: UInt32?,
        frameStreamPath: String?,
        isDriveMode: Bool,
        cameraAspect: Float,
        sceneRevision: Int,
        buildOverlay: @escaping (FreecamPose, Float) -> OverlayFrame,
        onOverlayFrame: @escaping (OverlayFrame) -> Void,
        onPictureScale: @escaping (SIMD2<Float>) -> Void
    ) {
        self.isDriveMode = isDriveMode
        self.cameraAspect = cameraAspect
        self.sceneRevision = sceneRevision
        self.buildOverlay = buildOverlay
        self.onOverlayFrame = onOverlayFrame
        self.onPictureScale = onPictureScale
        if self.iosurfaceId != iosurfaceId {
            self.iosurfaceId = iosurfaceId
            if let id = iosurfaceId {
                bindIOSurface(id: id)
            }
        }
        if self.frameStreamPath != frameStreamPath {
            unmapStream()
            self.frameStreamPath = frameStreamPath
            self.lastSequence = 0
        }
    }

    func mtkView(_ view: MTKView, drawableSizeWillChange size: CGSize) {
        lastOverlayRev = -1
    }

    /// Fits the picture inside the window without stretching it.
    private func fitPicture(_ view: MTKView) {
        var scale = SIMD2<Float>(1, 1)
        if let tex = liveTexture, view.drawableSize.width > 0, view.drawableSize.height > 0 {
            let window = Float(view.drawableSize.width / view.drawableSize.height)
            let picture = Float(tex.width) / Float(max(1, tex.height))
            if window > picture { scale.x = picture / window } else { scale.y = window / picture }
        }
        (view as? InteractiveMetalView)?.pictureScale = scale
        guard scale != pictureScale else { return }
        pictureScale = scale
        lastOverlayRev = -1
        onPictureScale?(scale)
    }

    func draw(in view: MTKView) {
        let now = CFAbsoluteTimeGetCurrent()
        let dt = Float(min(0.05, max(0.001, now - lastFrameTime)))
        lastFrameTime = now
        fitPicture(view)
        if let iv = view as? InteractiveMetalView {
            iv.stepTick(dt: dt)
            syncLockstepOverlay(view: iv)
        }

        if iosurfaceId == nil {
            pollEodfMmapFrame()
        }
        guard let drawable = view.currentDrawable,
              let rpd = view.currentRenderPassDescriptor,
              let queue = commandQueue,
              let cmdBuf = queue.makeCommandBuffer(),
              let enc = cmdBuf.makeRenderCommandEncoder(descriptor: rpd) else {
            return
        }

        if let tex = liveTexture, let pso = blitPipeline, let samp = samplerState {
            var scale = pictureScale
            enc.setRenderPipelineState(pso)
            enc.setVertexBytes(&scale, length: MemoryLayout<SIMD2<Float>>.size, index: 0)
            enc.setFragmentTexture(tex, index: 0)
            enc.setFragmentSamplerState(samp, index: 0)
            enc.drawPrimitives(type: .triangleStrip, vertexStart: 0, vertexCount: 4)
        }

        if !overlayVertices.isEmpty, let overlayBuffer, let lpso = overlayPipeline {
            enc.setRenderPipelineState(lpso)
            enc.setVertexBuffer(overlayBuffer, offset: 0, index: 0)
            enc.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: overlayVertices.count)
        }

        enc.endEncoding()
        cmdBuf.present(drawable)
        cmdBuf.commit()
    }

    /// Recomputes 3D gizmo/ruler overlay vertices in lockstep with `iv.cameraPose` right before encoding.
    private func syncLockstepOverlay(view: InteractiveMetalView) {
        if isDriveMode {
            if !overlayVertices.isEmpty { overlayVertices.removeAll(keepingCapacity: true) }
            return
        }
        guard view.drawableSize.width > 1, view.drawableSize.height > 1 else { return }
        let aspect = cameraAspect
        let pose = view.cameraPose
        if pose == lastOverlayPose && sceneRevision == lastOverlayRev && abs(aspect - lastOverlayAspect) < 0.005 {
            return
        }
        lastOverlayPose = pose
        lastOverlayRev = sceneRevision
        lastOverlayAspect = aspect

        guard let frame = buildOverlay?(pose, aspect) else { return }
        // Expand each 2D NDC line into a crisp 3.5px screen-space quad (2 triangles) so gizmos
        // and entity boxes are unmistakably visible on Retina displays (Metal .line is 1px only).
        let halfW = Float(3.5 / max(1.0, view.drawableSize.width))
        let halfH = Float(3.5 / max(1.0, view.drawableSize.height))
        var verts: [OverlayVertex] = []
        verts.reserveCapacity(frame.lines.count * 6)
        for l in frame.lines {
            let c = l.color.count >= 4
                ? SIMD4<Float>(l.color[0], l.color[1], l.color[2], l.color[3])
                : SIMD4<Float>(1, 1, 1, 1)
            let dx = l.x1 - l.x0
            let dy = l.y1 - l.y0
            let len = max(1e-5, sqrt(dx * dx + dy * dy))
            let nx = (-dy / len) * halfW
            let ny = (dx / len) * halfH
            let from = SIMD2<Float>(l.x0, l.y0) * pictureScale
            let to = SIMD2<Float>(l.x1, l.y1) * pictureScale
            let side = SIMD2<Float>(nx, ny)
            let (a, b, d, e) = (from - side, from + side, to - side, to + side)
            verts.append(OverlayVertex(pos: a, color: c))
            verts.append(OverlayVertex(pos: b, color: c))
            verts.append(OverlayVertex(pos: e, color: c))
            verts.append(OverlayVertex(pos: a, color: c))
            verts.append(OverlayVertex(pos: e, color: c))
            verts.append(OverlayVertex(pos: d, color: c))
        }
        overlayVertices = verts
        // A new buffer each time: the graphics chip may still be reading the last one.
        overlayBuffer = verts.isEmpty ? nil : device?.makeBuffer(
            bytes: verts, length: verts.count * MemoryLayout<OverlayVertex>.stride, options: .storageModeShared
        )

        if frame.labels != lastOverlayLabels || frame.forgeSnapTargetId != lastForgeTargetId {
            lastOverlayLabels = frame.labels
            lastForgeTargetId = frame.forgeSnapTargetId
            onOverlayFrame?(frame)
        }
    }

    private func bindIOSurface(id: UInt32) {
        guard let device, let surface = IOSurfaceLookup(id) else { return }
        let w = IOSurfaceGetWidth(surface)
        let h = IOSurfaceGetHeight(surface)
        guard w > 0, h > 0 else { return }
        let desc = MTLTextureDescriptor.texture2DDescriptor(
            pixelFormat: .bgra8Unorm,
            width: w,
            height: h,
            mipmapped: false
        )
        desc.usage = [.shaderRead]
        if let tex = device.makeTexture(descriptor: desc, iosurface: surface, plane: 0) {
            self.liveTexture = tex
            self.texWidth = w
            self.texHeight = h
        }
    }

    private func pollEodfMmapFrame() {
        guard let device, let path = frameStreamPath else { return }
        if mappedPtr == nil {
            let fd = open(path, O_RDONLY | O_CLOEXEC)
            if fd < 0 { return }
            var st = stat()
            if fstat(fd, &st) != 0 || st.st_size < 32 {
                close(fd)
                return
            }
            let size = Int(st.st_size)
            let ptr = mmap(nil, size, PROT_READ, MAP_SHARED, fd, 0)
            if ptr == MAP_FAILED {
                close(fd)
                return
            }
            mappedFd = fd
            mappedPtr = ptr
            mappedSize = size
        }

        guard let base = mappedPtr, mappedFd >= 0 else { return }
        // Fast lock-free sequence check first so we NEVER contend with eod's LOCK_EX when idle.
        let peekSeq = base.load(fromByteOffset: 24, as: UInt64.self)
        if peekSeq == lastSequence { return }

        if flock(mappedFd, LOCK_SH | LOCK_NB) != 0 { return }
        let magic = base.load(as: UInt32.self)
        let width = Int(base.load(fromByteOffset: 12, as: UInt32.self))
        let height = Int(base.load(fromByteOffset: 16, as: UInt32.self))
        let stride = Int(base.load(fromByteOffset: 20, as: UInt32.self))
        let seq = base.load(fromByteOffset: 24, as: UInt64.self)
        let byteCount = stride * height
        guard magic == 0x4644_4F45, seq != lastSequence, width > 0, height > 0,
              width <= 1280, height <= 720, byteCount > 0, 32 + byteCount <= mappedSize else {
            flock(mappedFd, LOCK_UN)
            return
        }
        if stagingBuffer.count < byteCount {
            stagingBuffer = [UInt8](repeating: 0, count: byteCount)
        }
        // Fast unified-memory memcpy (~0.15ms), then IMMEDIATELY release flock before Metal upload!
        stagingBuffer.withUnsafeMutableBytes { dst in
            if let dstBase = dst.baseAddress {
                memcpy(dstBase, base.advanced(by: 32), byteCount)
            }
        }
        flock(mappedFd, LOCK_UN)

        if liveTexture == nil || texWidth != width || texHeight != height {
            let desc = MTLTextureDescriptor.texture2DDescriptor(
                pixelFormat: .rgba8Unorm,
                width: width,
                height: height,
                mipmapped: false
            )
            desc.usage = [.shaderRead]
            liveTexture = device.makeTexture(descriptor: desc)
            texWidth = width
            texHeight = height
        }
        guard let tex = liveTexture else { return }
        stagingBuffer.withUnsafeBytes { src in
            if let srcBase = src.baseAddress {
                tex.replace(
                    region: MTLRegionMake2D(0, 0, width, height),
                    mipmapLevel: 0,
                    withBytes: srcBase,
                    bytesPerRow: stride
                )
            }
        }
        lastSequence = seq
    }

    nonisolated private func unmapStream() {
        if let ptr = mappedPtr, mappedSize > 0 {
            munmap(ptr, mappedSize)
        }
        if mappedFd >= 0 {
            close(mappedFd)
        }
        mappedPtr = nil
        mappedFd = -1
        mappedSize = 0
    }
}
