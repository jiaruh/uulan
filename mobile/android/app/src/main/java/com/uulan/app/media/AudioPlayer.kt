package com.uulan.app.media

import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioRouting
import android.media.AudioTrack
import android.os.Process
import com.uulan.app.core.UulanNative
import kotlin.concurrent.thread

/**
 * Low-latency 48 kHz stereo PCM [AudioTrack] pulling samples from Rust's AudioQueue
 * via [UulanNative.netAudioFormat] and [UulanNative.netAudioPop].
 */
class AudioPlayer(private val handle: Long) {
    @Volatile private var running = true
    @Volatile var muted = false
    @Volatile private var outputChanged = false

    private val worker = thread(name = "uulan-audio", isDaemon = true) { run() }

    fun stop() {
        running = false
        worker.join(1000)
    }

    private fun run() {
        runCatching { Process.setThreadPriority(Process.THREAD_PRIORITY_AUDIO) }
        val fmt = IntArray(2)
        while (running) {
            if (UulanNative.netAudioFormat(handle, fmt) && fmt[0] > 0 && fmt[1] > 0) {
                break
            }
            Thread.sleep(PlaybackPlan.IDLE_POLL_MS)
        }
        if (!running) return

        val sampleRate = fmt[0].takeIf { it > 0 } ?: PlaybackPlan.RATE
        val channels = fmt[1].coerceIn(1, 2)
        val chunkSamples = PlaybackPlan.CHUNK_FRAMES * channels
        val pcm = ShortArray(chunkSamples)
        val silence = ShortArray(chunkSamples)
        var output: Output? = null
        var emptyPolls = 0

        try {
            while (running) {
                val realSamples = UulanNative.netAudioPop(handle, pcm, chunkSamples, PlaybackPlan.PREBUFFER_MS)
                if (!running) break
                if (realSamples <= 0) {
                    if (++emptyPolls >= PlaybackPlan.PAUSE_AFTER_EMPTY_POLLS) {
                        output?.pause()
                    }
                    Thread.sleep(PlaybackPlan.IDLE_POLL_MS)
                    continue
                }
                emptyPolls = 0
                if (output != null && outputChanged) {
                    output.release()
                    output = null
                }
                if (output == null) {
                    outputChanged = false
                    output = Output.open(sampleRate, channels) { outputChanged = true }
                    if (output == null) {
                        Thread.sleep(PlaybackPlan.RETRY_MS)
                        continue
                    }
                }
                val buf = if (muted) silence else pcm
                if (!output.write(buf, chunkSamples)) {
                    output.release()
                    output = null
                }
            }
        } finally {
            output?.release()
        }
    }

    private class Output(
        private val track: AudioTrack,
        private val minFrames: Int,
        changed: () -> Unit,
    ) {
        @Volatile private var device = 0
        private var underruns = 0
        private var playing = false
        private val routing = AudioRouting.OnRoutingChangedListener { router ->
            val id = router.routedDevice?.id ?: 0
            if (device != 0 && id != 0 && id != device) changed()
            if (id != 0) device = id
        }

        init {
            track.addOnRoutingChangedListener(routing, null)
        }

        fun write(data: ShortArray, samples: Int): Boolean {
            if (!playing) {
                track.play()
                playing = true
                if (device == 0) device = track.routedDevice?.id ?: 0
            }
            val written = track.write(data, 0, samples, AudioTrack.WRITE_BLOCKING)
            if (written < 0) return false
            val count = track.underrunCount
            if (count > underruns) {
                underruns = count
                track.setBufferSizeInFrames(
                    PlaybackPlan.grown(track.bufferSizeInFrames, minFrames, track.bufferCapacityInFrames),
                )
            }
            return true
        }

        fun pause() {
            if (!playing) return
            runCatching {
                track.pause()
                track.flush()
            }
            playing = false
        }

        fun release() {
            runCatching { track.removeOnRoutingChangedListener(routing) }
            runCatching { track.release() }
        }

        companion object {
            fun open(sampleRate: Int, channels: Int, changed: () -> Unit): Output? {
                val channelMask = if (channels == 1) AudioFormat.CHANNEL_OUT_MONO else AudioFormat.CHANNEL_OUT_STEREO
                val minBytes = AudioTrack.getMinBufferSize(sampleRate, channelMask, AudioFormat.ENCODING_PCM_16BIT)
                if (minBytes <= 0) return null
                val frameBytes = channels * 2
                val track = try {
                    AudioTrack.Builder()
                        .setAudioAttributes(
                            AudioAttributes.Builder()
                                .setUsage(AudioAttributes.USAGE_MEDIA)
                                .setContentType(AudioAttributes.CONTENT_TYPE_MOVIE)
                                .build(),
                        )
                        .setAudioFormat(
                            AudioFormat.Builder()
                                .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                                .setSampleRate(sampleRate)
                                .setChannelMask(channelMask)
                                .build(),
                        )
                        .setBufferSizeInBytes(PlaybackPlan.capacityBytes(minBytes, frameBytes))
                        .setPerformanceMode(AudioTrack.PERFORMANCE_MODE_LOW_LATENCY)
                        .setTransferMode(AudioTrack.MODE_STREAM)
                        .build()
                } catch (_: Exception) {
                    return null
                }
                if (track.state != AudioTrack.STATE_INITIALIZED) {
                    track.release()
                    return null
                }
                track.setBufferSizeInFrames(
                    PlaybackPlan.startFrames(minBytes, frameBytes, track.bufferCapacityInFrames),
                )
                return Output(track, minBytes / frameBytes, changed)
            }
        }
    }
}

internal object PlaybackPlan {
    const val RATE = 48000
    const val FRAME_BYTES = 4
    const val CHUNK_FRAMES = 240
    const val PREBUFFER_MS = 30
    const val IDLE_POLL_MS = 10L
    const val PAUSE_AFTER_EMPTY_POLLS = 25
    const val RETRY_MS = 500L

    fun capacityBytes(minBytes: Int, frameBytes: Int = FRAME_BYTES): Int =
        3 * minBytes.coerceAtLeast(CHUNK_FRAMES * frameBytes)

    fun startFrames(minBytes: Int, frameBytes: Int = FRAME_BYTES, capacityFrames: Int): Int =
        (2 * minBytes / frameBytes).coerceAtLeast(2 * CHUNK_FRAMES).coerceAtMost(capacityFrames)

    fun grown(currentFrames: Int, minFrames: Int, capacityFrames: Int): Int =
        (currentFrames + minFrames).coerceAtMost(capacityFrames)
}
