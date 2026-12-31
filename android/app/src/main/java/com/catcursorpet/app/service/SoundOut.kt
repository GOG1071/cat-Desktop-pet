package com.catcursorpet.app.service

import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioTrack
import com.catcursorpet.app.engine.NativeEngine

/**
 * Pulls 10 ms stereo float chunks from the native mixer (`nativeAudioRender`, contract A7) into an AudioTrack on its
 * own thread. [start] returns false when the track cannot be opened; the caller shows the PACK step 13 text.
 */
class SoundOut(private val mixer: Long) {
    private var track: AudioTrack? = null
    private var thread: Thread? = null

    @Volatile private var running = false

    fun start(): Boolean {
        if (running) return true
        val chunk = FloatArray(SAMPLE_RATE / 100 * CHANNELS)
        val t = try {
            val min = AudioTrack.getMinBufferSize(SAMPLE_RATE, AudioFormat.CHANNEL_OUT_STEREO, AudioFormat.ENCODING_PCM_FLOAT)
            check(min > 0) { "getMinBufferSize returned $min" }
            AudioTrack.Builder()
                .setAudioAttributes(
                    AudioAttributes.Builder()
                        .setUsage(AudioAttributes.USAGE_GAME)
                        .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                        .build(),
                )
                .setAudioFormat(
                    AudioFormat.Builder()
                        .setEncoding(AudioFormat.ENCODING_PCM_FLOAT)
                        .setSampleRate(SAMPLE_RATE)
                        .setChannelMask(AudioFormat.CHANNEL_OUT_STEREO)
                        .build(),
                )
                .setBufferSizeInBytes(maxOf(min, chunk.size * Float.SIZE_BYTES * 4))
                .setTransferMode(AudioTrack.MODE_STREAM)
                .build()
        } catch (e: Exception) {
            CatLog.error("audio: cannot open AudioTrack", e)
            return false
        }
        if (t.state != AudioTrack.STATE_INITIALIZED) {
            CatLog.error("audio: AudioTrack not initialized")
            t.release()
            return false
        }
        track = t
        running = true
        t.play()
        thread = Thread({ pump(t, chunk) }, "catpet-audio").also { it.start() }
        return true
    }

    fun stop() {
        running = false
        thread?.join(STOP_JOIN_MS)
        thread = null
        track?.apply { runCatching { stop() }; release() }
        track = null
    }

    private fun pump(t: AudioTrack, chunk: FloatArray) {
        try {
            while (running) {
                NativeEngine.nativeAudioRender(mixer, chunk)
                val n = t.write(chunk, 0, chunk.size, AudioTrack.WRITE_BLOCKING)
                if (n < 0) { CatLog.error("audio: write failed ($n)"); PetState.set(soundUnavailable = true); break }
            }
        } catch (e: Exception) {
            CatLog.error("audio: pump stopped", e)
            PetState.set(soundUnavailable = true)
        }
    }

    companion object {
        const val SAMPLE_RATE = 48_000
        private const val CHANNELS = 2
        private const val STOP_JOIN_MS = 500L
    }
}
