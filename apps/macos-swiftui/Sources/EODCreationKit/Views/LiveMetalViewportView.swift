import Darwin
import IOSurface
import Metal
import MetalKit
import SwiftUI

/// ledger: EOD-LIVE-01
/// Zero-copy `IOSurface` Metal + `EODF` mmap live viewport host for `eod-recomp`.
struct LiveMetalViewportView: NSViewRepresentable {
    let iosurfaceId: UInt32?
    let frameStreamPath: String?
    let connected: Bool

    func makeCoordinator() -> MetalViewportCoordinator {
        MetalViewportCoordinator()
    }

    func makeNSView(context: Context) -> MTKView {
        let view = MTKView()
        view.device = MTLCreateSystemDefaultDevice()
        view.colorPixelFormat = .bgra8Unorm
        view.clearColor = MTLClearColor(red: 0.08, green: 0.09, blue: 0.11, alpha: 1.0)
        view.preferredFramesPerSecond = 60
        view.enableSetNeedsDisplay = false
        view.isPaused = false
        view.delegate = context.coordinator
        context.coordinator.configure(device: view.device)
        context.coordinator.updateSource(iosurfaceId: iosurfaceId, frameStreamPath: frameStreamPath)
        return view
    }

    func updateNSView(_ nsView: MTKView, context: Context) {
        context.coordinator.updateSource(iosurfaceId: iosurfaceId, frameStreamPath: frameStreamPath)
    }
}

final class MetalViewportCoordinator: NSObject, MTKViewDelegate {
    private var device: MTLDevice?
    private var commandQueue: MTLCommandQueue?
    private var pipelineState: MTLRenderPipelineState?
    private var samplerState: MTLSamplerState?

    private var iosurfaceId: UInt32?
    private var frameStreamPath: String?
    private var mappedFd: Int32 = -1
    private var mappedPtr: UnsafeMutableRawPointer?
    private var mappedSize: Int = 0
    private var lastSequence: UInt64 = 0
    private var liveTexture: MTLTexture?
    private var texWidth: Int = 0
    private var texHeight: Int = 0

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
    """

    deinit {
        unmapStream()
    }

    func configure(device: MTLDevice?) {
        guard let device else { return }
        self.device = device
        self.commandQueue = device.makeCommandQueue()

        if let lib = try? device.makeLibrary(source: Self.shaderSource, options: nil),
           let vf = lib.makeFunction(name: "v_main"),
           let ff = lib.makeFunction(name: "f_main") {
            let desc = MTLRenderPipelineDescriptor()
            desc.vertexFunction = vf
            desc.fragmentFunction = ff
            desc.colorAttachments[0].pixelFormat = .bgra8Unorm
            self.pipelineState = try? device.makeRenderPipelineState(descriptor: desc)
        }
        let sdesc = MTLSamplerDescriptor()
        sdesc.minFilter = .linear
        sdesc.magFilter = .linear
        self.samplerState = device.makeSamplerState(descriptor: sdesc)
    }

    func updateSource(iosurfaceId: UInt32?, frameStreamPath: String?) {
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

    func mtkView(_ view: MTKView, drawableSizeWillChange size: CGSize) {}

    func draw(in view: MTKView) {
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

        if let tex = liveTexture, let pso = pipelineState, let samp = samplerState,
           view.drawableSize.width > 0, view.drawableSize.height > 0 {
            let viewAspect = Float(view.drawableSize.width / view.drawableSize.height)
            let texAspect = Float(tex.width) / Float(max(1, tex.height))
            var scale = SIMD2<Float>(1.0, 1.0)
            if viewAspect > texAspect {
                scale.x = texAspect / viewAspect
            } else {
                scale.y = viewAspect / texAspect
            }
            enc.setRenderPipelineState(pso)
            enc.setVertexBytes(&scale, length: MemoryLayout<SIMD2<Float>>.size, index: 0)
            enc.setFragmentTexture(tex, index: 0)
            enc.setFragmentSamplerState(samp, index: 0)
            enc.drawPrimitives(type: .triangleStrip, vertexStart: 0, vertexCount: 4)
        }

        enc.endEncoding()
        cmdBuf.present(drawable)
        cmdBuf.commit()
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
        if flock(mappedFd, LOCK_SH | LOCK_NB) != 0 { return }
        defer { flock(mappedFd, LOCK_UN) }

        let magic = base.load(as: UInt32.self)
        guard magic == 0x4644_4F45 else { return } // "EODF" little-endian
        let width = Int(base.load(fromByteOffset: 12, as: UInt32.self))
        let height = Int(base.load(fromByteOffset: 16, as: UInt32.self))
        let stride = Int(base.load(fromByteOffset: 20, as: UInt32.self))
        let seq = base.load(fromByteOffset: 24, as: UInt64.self)

        guard seq != lastSequence, width > 0, height > 0, width <= 1280, height <= 720,
              32 + stride * height <= mappedSize else { return }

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
        let pixels = base.advanced(by: 32)
        tex.replace(
            region: MTLRegionMake2D(0, 0, width, height),
            mipmapLevel: 0,
            withBytes: pixels,
            bytesPerRow: stride
        )
        lastSequence = seq
    }

    private func unmapStream() {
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
