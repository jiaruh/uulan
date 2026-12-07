package com.uulan.app

import com.uulan.app.media.CodecEntry
import com.uulan.app.media.Configured
import com.uulan.app.media.Cutover
import com.uulan.app.media.DecoderChain
import com.uulan.app.media.Decoders
import com.uulan.app.media.Fault
import com.uulan.app.media.Setup
import com.uulan.app.media.StreamShape
import com.uulan.app.media.VideoDecoder
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test

class DecodersAndStreamShapeTest {
    @Test
    fun prefersHardwareLowLatencyAndSkipsKnownBad() {
        val entries = listOf(
            CodecEntry("OMX.qcom.video.decoder.hevcswvdec", hardware = true, lowLatency = true),
            CodecEntry("c2.android.hevc.decoder", hardware = false, softwareOnly = true),
            CodecEntry("c2.qti.hevc.decoder", hardware = true, lowLatency = false, sizeSupported = true),
            CodecEntry("c2.qti.hevc.decoder.low_latency", hardware = true, lowLatency = true, sizeSupported = true),
        )
        val chain = Decoders.chain(entries)
        assertEquals(
            listOf("c2.qti.hevc.decoder.low_latency", "c2.qti.hevc.decoder", "c2.android.hevc.decoder"),
            chain,
        )
        assertTrue(Decoders.operatingRate("c2.qti.hevc.decoder"))
        assertFalse(Decoders.operatingRate("c2.android.hevc.decoder"))
    }

    @Test
    fun formatKeysIncludeLowLatencyPriorityAndOperatingRate() {
        val vendor = mapOf(
            "vendor.qti-ext-dec-low-latency.enable" to Decoders.TYPE_INTEGER,
            "vendor.unknown.foo" to Decoders.TYPE_INTEGER,
        )
        val keys = Decoders.formatKeys(
            lowLatencyFeature = true,
            vendor = vendor,
            setup = Setup.Full,
            operatingRate = true,
        )
        assertEquals(1, keys["low-latency"])
        assertEquals(0, keys["priority"])
        assertEquals(Short.MAX_VALUE.toInt(), keys["operating-rate"])
        assertEquals(1, keys["vendor.qti-ext-dec-low-latency.enable"])
        assertFalse("vendor.unknown.foo" in keys)
    }

    @Test
    fun decoderChainMovesAfterTwoStrikesAndCutoverRebuildsOnSizeChange() {
        val chain = DecoderChain(listOf("hw", "sw"), strikesToMove = 2, windowMs = 30_000)
        assertEquals(DecoderChain.Step.Same, chain.fault(Fault.CodecError, 1000L))
        assertEquals(DecoderChain.Step.Next, chain.fault(Fault.CodecError, 2000L))
        assertEquals("sw", chain.current)

        val now = Configured(StreamShape.CODEC_H264, 1920, 1080)
        assertEquals(Cutover.Keep, Decoders.cutover(now, StreamShape.CODEC_H264, 1920, 1080))
        assertEquals(Cutover.Rebuild, Decoders.cutover(now, StreamShape.CODEC_H264, 2560, 1440))
        assertEquals(Cutover.Rebuild, Decoders.cutover(now, StreamShape.CODEC_HEVC, 1920, 1080))
    }

    @Test
    fun extractsAnnexBParameterSetsAndDetectsKeyframes() {
        // Minimal Annex-B SPS (NAL 7), PPS (NAL 8), IDR (NAL 5)
        val au = byteArrayOf(
            0, 0, 0, 1, 0x67, 0x42, 0x00, 0x1E,
            0, 0, 0, 1, 0x68, 0xCE.toByte(), 0x38, 0x80.toByte(),
            0, 0, 0, 1, 0x65, 0x88.toByte(), 0x84.toByte(),
        )
        assertTrue(VideoDecoder.isKeyframe(au, StreamShape.CODEC_H264))
        // Only the first bytes of a pooled array are the frame: without the IDR it isn't a keyframe.
        assertFalse(VideoDecoder.isKeyframe(au, StreamShape.CODEC_H264, 16))
        // A P slice (NAL 1) first: not a keyframe, whatever follows.
        val p = byteArrayOf(0, 0, 0, 1, 0x41, 0x9A.toByte(), 0, 0, 0, 1, 0x65, 0x88.toByte())
        assertFalse(VideoDecoder.isKeyframe(p, StreamShape.CODEC_H264))
        val ps = StreamShape.extractParameterSets(StreamShape.CODEC_H264, au)
        assertNotNull(ps)
        assertEquals(16, ps?.size)
    }
}
