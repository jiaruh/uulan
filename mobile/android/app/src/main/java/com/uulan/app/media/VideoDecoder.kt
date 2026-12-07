package com.uulan.app.media

import android.graphics.SurfaceTexture
import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaFormat
import android.os.Build
import android.os.Process
import android.os.SystemClock
import android.util.Log
import android.view.Surface
import java.nio.ByteBuffer
import java.util.concurrent.ArrayBlockingQueue
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicLong
import java.util.concurrent.atomic.AtomicReference
import java.util.concurrent.locks.ReentrantLock
import kotlin.concurrent.thread
import kotlin.concurrent.withLock
import kotlin.math.max

/**
 * Low-latency MediaCodec H.264 / HEVC hardware decoder writing directly to [texture] (consumed by [Renderer] onto SurfaceView).
 * Frames arrive from [UulanCallback.onFrame] via [enqueueFrame] and are decoded on a dedicated feeder/drainer thread pair.
 */
class VideoDecoder(
    private val onRequestKeyframe: (throttled: Boolean) -> Unit,
    private val onSize: (Int, Int) -> Unit,
) {
    val texture = SurfaceTexture(false)
    private val output = Surface(texture)

    private class PendingFrame(
        /** Pooled (see [FramePool]): the frame is the first [size] bytes. */
        val data: ByteArray,
        val size: Int,
        val frameId: Int,
        val isKey: Boolean,
        val codec: Int,
        val targetFps: Int,
    )

    private class Active(
        val codec: MediaCodec,
        val name: String,
        val epoch: Int,
        val config: Configured,
    )

    @Volatile private var running = true
    @Volatile var framesShown = 0L
        private set
    @Volatile var decodeMs = 0.0
        private set

    private val queue = ArrayBlockingQueue<PendingFrame>(64)
    private val pool = FramePool()
    private val queuedAt = ConcurrentHashMap<Long, Long>()
    private val lock = ReentrantLock(true)
    @Volatile private var active: Active? = null
    private var epochs = 0
    private val outputFault = AtomicReference<Pair<Int, Fault>?>(null)
    @Volatile private var failedEpoch = -1

    private val chains = HashMap<Int, DecoderChain>()
    private var streamCodec = -1
    private var targetFps = 120
    private var waitingForKeyframe = true
    private var lastAskAt = 0L
    private var keyframeFedAt = 0L
    private var retryAt = 0L
    private var largestFrame = 0
    private var lastFrameId = -1

    private val noOperatingRate = HashSet<String>()
    @Volatile private var activeOperatingRate = false

    private val fedSinceOutput = AtomicInteger()
    private val lastOutputAt = AtomicLong(SystemClock.elapsedRealtime())

    private val feeder = thread(name = "uulan-video-in", isDaemon = true) { feedLoop() }
    private val drainer = thread(name = "uulan-video-out", isDaemon = true) { drainLoop() }

    fun configureStream(hevc: Boolean, fps: Int) {
        val nextCodec = if (hevc) StreamShape.CODEC_HEVC else StreamShape.CODEC_H264
        targetFps = fps.coerceAtLeast(30)
        if (nextCodec != streamCodec) {
            streamCodec = nextCodec
            waitingForKeyframe = true
            lastFrameId = -1
            dropQueued()
        }
    }

    /**
     * Called non-blockingly from `udp-rx` thread (`UulanCallback.onFrame`). Copies [data] (valid
     * during the callback only) into a pooled array.
     */
    fun enqueueFrame(data: java.nio.ByteBuffer, frameId: Int, isKey: Boolean, hevc: Boolean, fps: Int) {
        if (!running) return
        val codec = if (hevc) StreamShape.CODEC_HEVC else StreamShape.CODEC_H264
        targetFps = fps.coerceAtLeast(30)
        val size = data.remaining()
        val array = pool.obtain(size)
        data.get(array, 0, size)
        val frame = PendingFrame(array, size, frameId, isKey, codec, targetFps)
        if (!queue.offer(frame)) {
            // Queue congested: drop queued non-key frames or oldest and request keyframe.
            dropQueued()
            waitingForKeyframe = true
            queue.offer(frame)
            askKeyframe(throttled = true)
        }
    }

    private fun dropQueued() {
        while (true) pool.recycle((queue.poll() ?: return).data)
    }

    fun stop() {
        running = false
        feeder.join(1000)
        drainer.join(1000)
        release()
        output.release()
        texture.release()
    }

    private fun askKeyframe(throttled: Boolean) {
        val now = SystemClock.elapsedRealtime()
        if (throttled && now - lastAskAt < ASK_GAP_MS) return
        lastAskAt = now
        onRequestKeyframe(throttled)
    }

    private fun feedLoop() {
        while (running) {
            outputFault.getAndSet(null)?.let { (epoch, fault) ->
                active?.takeIf { it.epoch == epoch }?.let { fail(it, fault) }
            }
            val frame = queue.poll(20, TimeUnit.MILLISECONDS)
            if (!running) break
            if (frame != null) {
                try {
                    feed(frame)
                } catch (e: Exception) {
                    Log.w(TAG, "decode feed exception: $e")
                    active?.let { fail(it, Fault.CodecError) }
                    waitingForKeyframe = true
                    askKeyframe(throttled = true)
                } finally {
                    pool.recycle(frame.data)
                }
            }
            checkStall()
        }
    }

    private fun feed(frame: PendingFrame) {
        if (frame.codec != streamCodec) {
            streamCodec = frame.codec
            waitingForKeyframe = true
            lastFrameId = -1
        }
        if (lastFrameId >= 0 && frame.frameId != lastFrameId + 1 && !frame.isKey) {
            // Packet/frame discontinuity detected: drop until next keyframe and ask host for IDR.
            waitingForKeyframe = true
            askKeyframe(throttled = true)
            return
        }
        val keyframe = frame.isKey || isKeyframe(frame.data, frame.codec, frame.size)
        if (!keyframe && waitingForKeyframe) {
            askKeyframe(throttled = true)
            return
        }
        if (keyframe) {
            if (SystemClock.elapsedRealtime() < retryAt || !prepare(frame.data, frame.size, frame.codec, frame.targetFps)) {
                waitingForKeyframe = true
                askKeyframe(throttled = true)
                return
            }
            waitingForKeyframe = false
        }
        val current = active ?: run {
            waitingForKeyframe = true
            return
        }
        lastFrameId = frame.frameId
        queueToCodec(current, frame.data, frame.size, frame.frameId, keyframe)
    }

    private fun prepare(data: ByteArray, size: Int, codec: Int, fps: Int): Boolean {
        val shape = StreamShape.parse(codec, data, size)
        if (shape?.chroma444 == true && !DeviceCodecs.hasHardwareHevc444()) {
            Log.w(TAG, "received 4:4:4 stream (${shape.width}x${shape.height}) on device without HEVC 4:4:4 decoder support")
        }
        val current = active
        return when (Decoders.cutover(current?.config, codec, shape?.width ?: 0, shape?.height ?: 0)) {
            Cutover.Keep -> true
            Cutover.Rebuild -> start(codec, shape, fps)
        }
    }

    private fun start(codecId: Int, shape: StreamShape?, fps: Int): Boolean {
        release()
        val mime = mimeOf(codecId)
        val width = shape?.width ?: DEFAULT_WIDTH
        val height = shape?.height ?: DEFAULT_HEIGHT
        val chain = chains.getOrPut(codecId) {
            DecoderChain(DeviceCodecs.chain(mime, width, height)).also {
                Log.i(TAG, "decoder chain for $mime (${width}x$height): ${it.names.joinToString(" -> ") { n -> n.ifEmpty { "default" } }}")
            }
        }
        for (attempt in 0 until chain.size) {
            val name = chain.current ?: break
            val opened = open(name, mime, width, height, fps)
            if (opened != null) {
                install(opened, name, codecId, width, height, shape != null)
                return true
            }
            chain.fault(Fault.StartFailed, SystemClock.elapsedRealtime())
        }
        retryAt = SystemClock.elapsedRealtime() + RETRY_MS
        Log.w(TAG, "no decoder for $mime started; retry in ${RETRY_MS}ms")
        return false
    }

    private class Opened(val codec: MediaCodec, val operatingRate: Boolean)

    private fun open(name: String, mime: String, width: Int, height: Int, fps: Int): Opened? {
        for (setup in Setup.entries) {
            val plain = setup == Setup.Plain
            val codec = try {
                if (name.isEmpty()) MediaCodec.createDecoderByType(mime) else MediaCodec.createByCodecName(name)
            } catch (e: Exception) {
                Log.w(TAG, "decoder $name creation failed: $e")
                return null
            }
            try {
                val caps = codec.codecInfo.getCapabilitiesForType(mime)
                val format = MediaFormat.createVideoFormat(mime, width, height)
                if (!plain) {
                    format.setInteger(MediaFormat.KEY_MAX_INPUT_SIZE, inputSize(width, height))
                    val lowLatency = Build.VERSION.SDK_INT >= 30 &&
                        caps.isFeatureSupported(MediaCodecInfo.CodecCapabilities.FEATURE_LowLatency)
                    val vendor = if (setup == Setup.Full) vendorParameters(codec) else emptyMap()
                    val qtiRate = setup == Setup.Full && Decoders.operatingRate(name) && name !in noOperatingRate
                    val keys = Decoders.formatKeys(
                        lowLatencyFeature = lowLatency,
                        vendor = vendor,
                        setup = setup,
                        operatingRate = qtiRate,
                        targetFps = fps,
                    )
                    for ((k, v) in keys) {
                        if (v is Long) format.setLong(k, v) else format.setInteger(k, v.toInt())
                    }
                    Log.i(TAG, "opening $name ($mime ${width}x$height $setup): ${keys.entries.joinToString { "${it.key}=${it.value}" }}")
                } else {
                    Log.i(TAG, "opening $name ($mime ${width}x$height Plain)")
                }
                codec.configure(format, output, null, 0)
                codec.start()
                return Opened(codec, setup == Setup.Full && format.containsKey("operating-rate"))
            } catch (e: Exception) {
                Log.w(TAG, "decoder $name failed with $setup: $e")
                runCatching { codec.release() }
            }
        }
        return null
    }

    private fun vendorParameters(codec: MediaCodec): Map<String, Int> {
        if (Build.VERSION.SDK_INT < 31) return emptyMap()
        return runCatching {
            codec.supportedVendorParameters.associateWith { name ->
                runCatching { codec.getParameterDescriptor(name)?.type ?: -1 }.getOrDefault(-1)
            }
        }.getOrDefault(emptyMap())
    }

    private fun inputSize(width: Int, height: Int): Int =
        max(width * height, largestFrame + largestFrame / 2).coerceIn(MIN_INPUT, MAX_INPUT)

    private fun install(opened: Opened, name: String, codecId: Int, width: Int, height: Int, sized: Boolean) {
        val cfg = Configured(codec = codecId, width = if (sized) width else 0, height = if (sized) height else 0)
        lock.withLock { active = Active(opened.codec, name, ++epochs, cfg) }
        activeOperatingRate = opened.operatingRate
        fedSinceOutput.set(0)
        lastOutputAt.set(SystemClock.elapsedRealtime())
        Log.i(TAG, "decoding ${mimeOf(codecId)} ${width}x$height with ${name.ifEmpty { "default" }} (epoch=$epochs)")
    }

    private fun release() {
        val old = lock.withLock { active.also { active = null } } ?: return
        runCatching { old.codec.stop() }
        runCatching { old.codec.release() }
    }

    private fun queueToCodec(current: Active, data: ByteArray, size: Int, frameId: Int, keyframe: Boolean) {
        val codec = current.codec
        try {
            val since = SystemClock.elapsedRealtime()
            var index = codec.dequeueInputBuffer(INPUT_WAIT_US)
            while (index < 0) {
                if (!running || failedEpoch == current.epoch) return
                if (SystemClock.elapsedRealtime() - since > STUCK_MS) {
                    fail(current, Fault.Stuck)
                    return
                }
                index = codec.dequeueInputBuffer(INPUT_WAIT_US)
            }
            val input = codec.getInputBuffer(index)
            if (input == null || input.capacity() < size) {
                codec.queueInputBuffer(index, 0, 0, 0, 0)
                largestFrame = max(largestFrame, size)
                fail(current, Fault.Stuck)
                return
            }
            input.clear()
            input.put(data, 0, size)
            val ptsUs = (frameId.toLong() and 0xFFFFFFFFL) * 8333L
            val flags = if (keyframe) MediaCodec.BUFFER_FLAG_KEY_FRAME else 0
            codec.queueInputBuffer(index, 0, size, ptsUs, flags)
            if (queuedAt.size > 256) queuedAt.clear()
            queuedAt[ptsUs] = SystemClock.elapsedRealtimeNanos()
        } catch (e: Exception) {
            val fault = classify(e)
            if (fault != null) {
                fail(current, fault)
            } else {
                waitingForKeyframe = true
                askKeyframe(throttled = true)
            }
            return
        }
        fedSinceOutput.incrementAndGet()
        if (keyframe) keyframeFedAt = SystemClock.elapsedRealtime()
    }

    private fun checkStall() {
        val current = active ?: return
        val now = SystemClock.elapsedRealtime()
        val since = lastOutputAt.get()
        if (now - since <= STALL_MS) return
        val fed = fedSinceOutput.get()
        val afterKeyframe = keyframeFedAt >= since
        if (afterKeyframe && fed >= NO_PICTURE_FRAMES) {
            Log.w(TAG, "decoder ${current.name} produced no picture after $fed frames following keyframe")
            fail(current, Fault.NoPicture)
        } else if (!afterKeyframe && fed >= STALL_FRAMES) {
            fedSinceOutput.set(0)
            lastOutputAt.set(now)
            waitingForKeyframe = true
            askKeyframe(throttled = true)
        }
    }

    private fun fail(current: Active, fault: Fault) {
        if (active !== current) return
        val now = SystemClock.elapsedRealtime()
        val chain = chains[current.config.codec]
        val step = chain?.fault(fault, now) ?: DecoderChain.Step.Same
        Log.w(TAG, "decoder ${current.name} fault=$fault -> $step (next=${chain?.current})")
        if (activeOperatingRate && fault != Fault.Reclaimed) noOperatingRate.add(current.name)
        release()
        if (step == DecoderChain.Step.Wrapped) retryAt = now + RETRY_MS
        fedSinceOutput.set(0)
        lastOutputAt.set(now)
        waitingForKeyframe = true
        lastAskAt = 0
        askKeyframe(throttled = false)
    }

    private fun drainLoop() {
        runCatching { Process.setThreadPriority(Process.THREAD_PRIORITY_DISPLAY) }
        val info = MediaCodec.BufferInfo()
        while (running) {
            val current = active
            if (current == null || current.epoch == failedEpoch) {
                SystemClock.sleep(2)
                continue
            }
            lock.withLock {
                if (active === current) drain(current, info)
            }
        }
    }

    private fun drain(current: Active, info: MediaCodec.BufferInfo) {
        val codec = current.codec
        try {
            var newest = codec.dequeueOutputBuffer(info, OUTPUT_WAIT_US)
            if (newest == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
                reportSize(codec.outputFormat)
                return
            }
            if (newest < 0) return
            var changed = false
            while (true) {
                val next = codec.dequeueOutputBuffer(info, 0)
                if (next >= 0) {
                    codec.releaseOutputBuffer(newest, false)
                    newest = next
                    continue
                }
                changed = next == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED
                break
            }
            codec.releaseOutputBuffer(newest, true)
            queuedAt.remove(info.presentationTimeUs)?.let { at ->
                val ms = (SystemClock.elapsedRealtimeNanos() - at) / 1e6
                decodeMs = if (decodeMs == 0.0) ms else decodeMs + (ms - decodeMs) / 16.0
            }
            framesShown++
            fedSinceOutput.set(0)
            lastOutputAt.set(SystemClock.elapsedRealtime())
            if (changed) reportSize(codec.outputFormat)
        } catch (e: Exception) {
            val fault = classify(e) ?: return
            failedEpoch = current.epoch
            outputFault.set(current.epoch to fault)
        }
    }

    private fun reportSize(format: MediaFormat) {
        val width = if (format.containsKey("crop-right") && format.containsKey("crop-left")) {
            format.getInteger("crop-right") - format.getInteger("crop-left") + 1
        } else {
            format.getInteger(MediaFormat.KEY_WIDTH)
        }
        val height = if (format.containsKey("crop-bottom") && format.containsKey("crop-top")) {
            format.getInteger("crop-bottom") - format.getInteger("crop-top") + 1
        } else {
            format.getInteger(MediaFormat.KEY_HEIGHT)
        }
        if (width > 0 && height > 0) onSize(width, height)
    }

    companion object {
        private const val TAG = "uulan"
        private const val STALL_FRAMES = 3
        private const val NO_PICTURE_FRAMES = 6
        private const val STALL_MS = 1000L
        private const val STUCK_MS = 1000L
        private const val ASK_GAP_MS = 500L
        private const val RETRY_MS = 2000L
        private const val INPUT_WAIT_US = 10_000L
        private const val OUTPUT_WAIT_US = 5_000L
        private const val DEFAULT_WIDTH = 1920
        private const val DEFAULT_HEIGHT = 1080
        private const val MIN_INPUT = 1 shl 20
        private const val MAX_INPUT = 16 shl 20

        fun mimeOf(codec: Int): String = when (codec) {
            StreamShape.CODEC_HEVC -> MediaFormat.MIMETYPE_VIDEO_HEVC
            else -> MediaFormat.MIMETYPE_VIDEO_AVC
        }

        /**
         * Whether the access unit in the first [size] bytes is a keyframe: decided by its first
         * picture (VCL) NAL unit, which comes right after the few parameter sets, so this reads a
         * handful of bytes instead of the whole frame.
         */
        fun isKeyframe(data: ByteArray, codec: Int, size: Int = data.size): Boolean {
            val end = size.coerceIn(0, data.size)
            var i = 0
            while (i + 3 < end) {
                if (data[i].toInt() == 0 && data[i + 1].toInt() == 0 && data[i + 2].toInt() == 1) {
                    val header = data[i + 3].toInt() and 0xFF
                    if (codec == StreamShape.CODEC_HEVC) {
                        val type = (header shr 1) and 0x3F
                        if (type < 32) return type in 16..21
                    } else {
                        val type = header and 0x1F
                        if (type in 1..5) return type == 5
                    }
                    i += 3
                } else {
                    i++
                }
            }
            return false
        }

        private fun classify(e: Exception): Fault? {
            if (e is MediaCodec.CodecException) {
                if (e.isTransient) return null
                if (e.errorCode == MediaCodec.CodecException.ERROR_RECLAIMED) return Fault.Reclaimed
            }
            return Fault.CodecError
        }
    }
}
