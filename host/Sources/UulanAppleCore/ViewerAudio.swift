import AVFoundation
import Foundation

/// Plays the host's sound (48 kHz s16 PCM). The jitter queue is the session's (Rust AudioQueue,
/// shared with the Windows viewer): it waits for 30 ms after an underrun and drops back to 40 ms
/// whenever more than 120 ms piles up; this only pulls from it on the render thread.
public final class AudioPlayer {
    private let engine = AVAudioEngine()
    private var node: AVAudioSourceNode?
    private let session: ViewerSession
    private let rate = 48_000
    private static let prebufferMs: UInt32 = 30
    /// Interleaved s16 as the host sends it (render thread only).
    private var scratch = [Int16](repeating: 0, count: 8192)

    public init(session: ViewerSession) {
        self.session = session
    }

    public func start() -> Bool {
        #if os(iOS)
        let audioSession = AVAudioSession.sharedInstance()
        do {
            try audioSession.setCategory(.playback, mode: .default, options: [.mixWithOthers])
            try audioSession.setPreferredSampleRate(Double(rate))
            try audioSession.setPreferredIOBufferDuration(0.005)
            try audioSession.setActive(true)
        } catch {
            log("viewer: AVAudioSession activation failed: \(error)")
        }
        #endif
        guard let fmt = AVAudioFormat(standardFormatWithSampleRate: Double(rate), channels: 2) else { return false }
        let n = AVAudioSourceNode(format: fmt) { [unowned self] _, _, frameCount, abl -> OSStatus in
            render(Int(frameCount), UnsafeMutableAudioBufferListPointer(abl))
            return noErr
        }
        node = n
        engine.attach(n)
        engine.connect(n, to: engine.mainMixerNode, format: fmt)
        do {
            try engine.start()
            return true
        } catch {
            log("viewer: audio output failed: \(error)")
            return false
        }
    }

    public func stop() {
        engine.stop()
        engine.reset()
        if let n = node {
            engine.detach(n)
            node = nil
        }
        #if os(iOS)
        try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
        #endif
    }

    private func render(_ frames: Int, _ abl: UnsafeMutableAudioBufferListPointer) {
        guard abl.count >= 2,
              let l = abl[0].mData?.assumingMemoryBound(to: Float.self),
              let r = abl[1].mData?.assumingMemoryBound(to: Float.self) else { return }
        guard let (sr, ch) = session.audioFormat(), sr == rate, ch > 0, ch <= scratch.count else {
            for i in 0..<frames { l[i] = 0; r[i] = 0 }
            return
        }
        var done = 0
        while done < frames {
            let n = min(frames - done, scratch.count / ch)
            scratch.withUnsafeMutableBufferPointer { p in
                _ = session.audioPop(p.baseAddress!, n * ch, prebufferMs: Self.prebufferMs)
                for i in 0..<n {
                    let a = p[i * ch]
                    l[done + i] = Float(a) / 32768
                    r[done + i] = Float(ch > 1 ? p[i * ch + 1] : a) / 32768
                }
            }
            done += n
        }
    }
}
