package com.uulan.app.media

import android.graphics.SurfaceTexture
import android.opengl.EGL14
import android.opengl.EGLConfig
import android.opengl.EGLContext
import android.opengl.EGLDisplay
import android.opengl.EGLSurface
import android.opengl.GLES11Ext
import android.opengl.GLES20
import android.os.Handler
import android.os.HandlerThread
import android.os.Process
import android.util.Log
import android.view.Surface
import com.uulan.app.input.Area
import com.uulan.app.input.PictureLayout
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.FloatBuffer
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger

/**
 * Renders decoded [SurfaceTexture] frames onto a [SurfaceView] via EGL/GLES20 with swap interval 0.
 * Keeping the decoder bound to [SurfaceTexture] avoids resetting MediaCodec on rotation or keyboard resize.
 */
class Renderer(private val texture: SurfaceTexture, private val onBroken: () -> Unit) {
    private val thread = HandlerThread("uulan-render", Process.THREAD_PRIORITY_DISPLAY).apply { start() }
    private val handler = Handler(thread.looper)

    @Volatile private var placement = Area(0f, 0f, 1f, 1f)
    @Volatile private var stopped = false
    private val framesWaiting = AtomicInteger()
    private val drawPosted = AtomicBoolean()

    private var display: EGLDisplay = EGL14.EGL_NO_DISPLAY
    private var config: EGLConfig? = null
    private var context: EGLContext = EGL14.EGL_NO_CONTEXT
    private var idle: EGLSurface = EGL14.EGL_NO_SURFACE
    private var window: EGLSurface = EGL14.EGL_NO_SURFACE
    private var windowWidth = 0
    private var windowHeight = 0
    private var program = 0
    private var textureId = 0
    private var attached = false
    private var positionAt = 0
    private var coordAt = 0
    private var matrixAt = 0
    private var frameAt = 0
    private var haveFrame = false
    private var gaveUp = false

    private val frameMatrix = FloatArray(16)
    private val corners: FloatBuffer = floats(8)
    private val coords: FloatBuffer = floats(8).apply {
        put(floatArrayOf(0f, 0f, 1f, 0f, 0f, 1f, 1f, 1f))
        position(0)
    }
    private val drawTask = Runnable {
        drawPosted.set(false)
        draw()
    }

    init {
        handler.post {
            texture.setOnFrameAvailableListener({
                framesWaiting.incrementAndGet()
                requestDraw()
            }, handler)
            if (!setUp()) broken("GL initialization failed")
        }
    }

    fun place(area: Area) {
        placement = area
        requestDraw()
    }

    fun setWindow(surface: Surface, width: Int, height: Int) {
        handler.post { attachWindow(surface, width, height) }
    }

    fun dropWindow() {
        runAndWait(WAIT_MS) { detachWindow() }
    }

    fun redraw(done: Runnable) {
        val posted = handler.post {
            try {
                draw()
            } finally {
                done.run()
            }
        }
        if (!posted) done.run()
    }

    fun redrawAndWait() {
        runAndWait(WAIT_MS) { draw() }
    }

    fun stop() {
        if (stopped) return
        stopped = true
        runAndWait(WAIT_MS) { tearDown() }
        thread.quitSafely()
    }

    private fun requestDraw() {
        if (!stopped && !drawPosted.getAndSet(true)) handler.post(drawTask)
    }

    private fun runAndWait(ms: Long, task: () -> Unit) {
        val done = CountDownLatch(1)
        val posted = handler.post {
            try {
                task()
            } finally {
                done.countDown()
            }
        }
        if (posted) done.await(ms, TimeUnit.MILLISECONDS)
    }

    private fun broken(why: String) {
        if (gaveUp) return
        gaveUp = true
        Log.w(TAG, "renderer: $why (EGL error ${EGL14.eglGetError()})")
        if (!stopped) onBroken()
    }

    private fun setUp(): Boolean {
        display = EGL14.eglGetDisplay(EGL14.EGL_DEFAULT_DISPLAY)
        if (display == EGL14.EGL_NO_DISPLAY) return false
        val version = IntArray(2)
        if (!EGL14.eglInitialize(display, version, 0, version, 1)) {
            display = EGL14.EGL_NO_DISPLAY
            return false
        }
        val withIdle = chooseConfig(EGL14.EGL_WINDOW_BIT or EGL14.EGL_PBUFFER_BIT)
        config = withIdle ?: chooseConfig(EGL14.EGL_WINDOW_BIT) ?: return false
        context = EGL14.eglCreateContext(
            display,
            config,
            EGL14.EGL_NO_CONTEXT,
            intArrayOf(EGL14.EGL_CONTEXT_CLIENT_VERSION, 2, EGL14.EGL_NONE),
            0,
        )
        if (context == EGL14.EGL_NO_CONTEXT) return false
        if (withIdle != null) {
            idle = EGL14.eglCreatePbufferSurface(
                display,
                config,
                intArrayOf(EGL14.EGL_WIDTH, 1, EGL14.EGL_HEIGHT, 1, EGL14.EGL_NONE),
                0,
            ) ?: EGL14.EGL_NO_SURFACE
        }
        return !makeIdle() || prepareGl()
    }

    private fun chooseConfig(surfaces: Int): EGLConfig? {
        val attributes = intArrayOf(
            EGL14.EGL_RED_SIZE, 8,
            EGL14.EGL_GREEN_SIZE, 8,
            EGL14.EGL_BLUE_SIZE, 8,
            EGL14.EGL_RENDERABLE_TYPE, EGL14.EGL_OPENGL_ES2_BIT,
            EGL14.EGL_SURFACE_TYPE, surfaces,
            EGL14.EGL_NONE,
        )
        val configs = arrayOfNulls<EGLConfig>(64)
        val count = IntArray(1)
        if (!EGL14.eglChooseConfig(display, attributes, 0, configs, 0, configs.size, count, 0)) return null
        val found = configs.take(count[0].coerceIn(0, configs.size)).filterNotNull()
        val value = IntArray(1)
        fun size(cfg: EGLConfig, attr: Int): Int =
            if (EGL14.eglGetConfigAttrib(display, cfg, attr, value, 0)) value[0] else -1
        fun rgb8(cfg: EGLConfig): Boolean =
            size(cfg, EGL14.EGL_RED_SIZE) == 8 && size(cfg, EGL14.EGL_GREEN_SIZE) == 8 && size(cfg, EGL14.EGL_BLUE_SIZE) == 8
        return found.firstOrNull { rgb8(it) && size(it, EGL14.EGL_ALPHA_SIZE) == 0 }
            ?: found.firstOrNull { rgb8(it) }
            ?: found.firstOrNull()
    }

    private fun makeIdle(): Boolean {
        if (context == EGL14.EGL_NO_CONTEXT) return false
        return EGL14.eglMakeCurrent(display, idle, idle, context)
    }

    private fun releaseCurrent() {
        if (display != EGL14.EGL_NO_DISPLAY) {
            EGL14.eglMakeCurrent(display, EGL14.EGL_NO_SURFACE, EGL14.EGL_NO_SURFACE, EGL14.EGL_NO_CONTEXT)
        }
    }

    private fun prepareGl(): Boolean {
        if (attached) return true
        if (program == 0) {
            program = buildProgram()
            if (program == 0) return false
            positionAt = GLES20.glGetAttribLocation(program, "position")
            coordAt = GLES20.glGetAttribLocation(program, "coord")
            matrixAt = GLES20.glGetUniformLocation(program, "frameMatrix")
            frameAt = GLES20.glGetUniformLocation(program, "frame")
        }
        val ids = IntArray(1)
        GLES20.glGenTextures(1, ids, 0)
        textureId = ids[0]
        GLES20.glBindTexture(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, textureId)
        GLES20.glTexParameteri(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, GLES20.GL_TEXTURE_MIN_FILTER, GLES20.GL_LINEAR)
        GLES20.glTexParameteri(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, GLES20.GL_TEXTURE_MAG_FILTER, GLES20.GL_LINEAR)
        GLES20.glTexParameteri(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, GLES20.GL_TEXTURE_WRAP_S, GLES20.GL_CLAMP_TO_EDGE)
        GLES20.glTexParameteri(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, GLES20.GL_TEXTURE_WRAP_T, GLES20.GL_CLAMP_TO_EDGE)
        try {
            texture.attachToGLContext(textureId)
            attached = true
        } catch (e: Exception) {
            Log.w(TAG, "renderer: failed to attach texture: $e")
            GLES20.glDeleteTextures(1, ids, 0)
            textureId = 0
            return false
        }
        return true
    }

    private fun buildProgram(): Int {
        val vertex = compile(GLES20.GL_VERTEX_SHADER, VERTEX)
        val fragment = compile(GLES20.GL_FRAGMENT_SHADER, FRAGMENT)
        if (vertex == 0 || fragment == 0) return 0
        val p = GLES20.glCreateProgram()
        GLES20.glAttachShader(p, vertex)
        GLES20.glAttachShader(p, fragment)
        GLES20.glLinkProgram(p)
        GLES20.glDeleteShader(vertex)
        GLES20.glDeleteShader(fragment)
        val linked = IntArray(1)
        GLES20.glGetProgramiv(p, GLES20.GL_LINK_STATUS, linked, 0)
        if (linked[0] == 0) {
            GLES20.glDeleteProgram(p)
            return 0
        }
        return p
    }

    private fun compile(type: Int, source: String): Int {
        val shader = GLES20.glCreateShader(type)
        GLES20.glShaderSource(shader, source)
        GLES20.glCompileShader(shader)
        val compiled = IntArray(1)
        GLES20.glGetShaderiv(shader, GLES20.GL_COMPILE_STATUS, compiled, 0)
        if (compiled[0] == 0) {
            GLES20.glDeleteShader(shader)
            return 0
        }
        return shader
    }

    private fun attachWindow(surface: Surface, width: Int, height: Int) {
        if (stopped || gaveUp || context == EGL14.EGL_NO_CONTEXT) return
        detachWindow()
        if (!surface.isValid) return
        val made = try {
            EGL14.eglCreateWindowSurface(display, config, surface, intArrayOf(EGL14.EGL_NONE), 0)
        } catch (_: Exception) {
            null
        }
        if (made == null || made == EGL14.EGL_NO_SURFACE) return
        window = made
        val size = IntArray(1)
        windowWidth = if (EGL14.eglQuerySurface(display, made, EGL14.EGL_WIDTH, size, 0)) size[0] else width
        windowHeight = if (EGL14.eglQuerySurface(display, made, EGL14.EGL_HEIGHT, size, 0)) size[0] else height
        if (EGL14.eglMakeCurrent(display, made, made, context)) {
            EGL14.eglSwapInterval(display, 0)
        }
        draw()
    }

    private fun detachWindow() {
        if (window == EGL14.EGL_NO_SURFACE) return
        if (!makeIdle()) releaseCurrent()
        EGL14.eglDestroySurface(display, window)
        window = EGL14.EGL_NO_SURFACE
    }

    private fun latch(): Boolean {
        val waiting = framesWaiting.getAndSet(0)
        if (waiting == 0 || !attached) {
            if (!attached) framesWaiting.addAndGet(waiting)
            return false
        }
        return try {
            repeat(waiting) { texture.updateTexImage() }
            texture.getTransformMatrix(frameMatrix)
            haveFrame = true
            true
        } catch (_: Exception) {
            false
        }
    }

    private fun draw() {
        if (stopped || gaveUp || context == EGL14.EGL_NO_CONTEXT) return
        val target = window
        if (target == EGL14.EGL_NO_SURFACE) {
            if (makeIdle()) {
                if (prepareGl()) latch() else broken("GL objects failed")
            }
            return
        }
        if (!EGL14.eglMakeCurrent(display, target, target, context)) {
            if (EGL14.eglGetError() == EGL14.EGL_CONTEXT_LOST) broken("GL context lost") else detachWindow()
            return
        }
        if (!prepareGl()) {
            broken("GL objects failed")
            return
        }
        latch()
        GLES20.glViewport(0, 0, windowWidth, windowHeight)
        GLES20.glClearColor(0f, 0f, 0f, 1f)
        GLES20.glClear(GLES20.GL_COLOR_BUFFER_BIT)
        if (haveFrame) {
            GLES20.glUseProgram(program)
            GLES20.glActiveTexture(GLES20.GL_TEXTURE0)
            GLES20.glBindTexture(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, textureId)
            GLES20.glUniform1i(frameAt, 0)
            GLES20.glUniformMatrix4fv(matrixAt, 1, false, frameMatrix, 0)
            corners.put(PictureLayout.corners(placement)).position(0)
            GLES20.glVertexAttribPointer(positionAt, 2, GLES20.GL_FLOAT, false, 0, corners)
            GLES20.glEnableVertexAttribArray(positionAt)
            GLES20.glVertexAttribPointer(coordAt, 2, GLES20.GL_FLOAT, false, 0, coords)
            GLES20.glEnableVertexAttribArray(coordAt)
            GLES20.glDrawArrays(GLES20.GL_TRIANGLE_STRIP, 0, 4)
        }
        if (!EGL14.eglSwapBuffers(display, target)) {
            if (EGL14.eglGetError() == EGL14.EGL_CONTEXT_LOST) broken("GL context lost") else detachWindow()
        }
    }

    private fun tearDown() {
        texture.setOnFrameAvailableListener(null)
        detachWindow()
        if (context != EGL14.EGL_NO_CONTEXT && makeIdle()) {
            if (attached) {
                runCatching { texture.detachFromGLContext() }
            }
            if (program != 0) GLES20.glDeleteProgram(program)
        }
        attached = false
        program = 0
        releaseCurrent()
        if (idle != EGL14.EGL_NO_SURFACE) EGL14.eglDestroySurface(display, idle)
        idle = EGL14.EGL_NO_SURFACE
        if (context != EGL14.EGL_NO_CONTEXT) EGL14.eglDestroyContext(display, context)
        context = EGL14.EGL_NO_CONTEXT
        if (display != EGL14.EGL_NO_DISPLAY) EGL14.eglTerminate(display)
        display = EGL14.EGL_NO_DISPLAY
        EGL14.eglReleaseThread()
    }

    companion object {
        private const val TAG = "uulan"
        private const val WAIT_MS = 1000L

        private fun floats(count: Int): FloatBuffer =
            ByteBuffer.allocateDirect(count * 4).order(ByteOrder.nativeOrder()).asFloatBuffer()

        private const val VERTEX = """
attribute vec4 position;
attribute vec4 coord;
uniform mat4 frameMatrix;
varying vec2 at;
void main() {
    gl_Position = position;
    at = (frameMatrix * coord).xy;
}
"""

        private const val FRAGMENT = """#extension GL_OES_EGL_image_external : require
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
varying vec2 at;
uniform samplerExternalOES frame;
void main() {
    gl_FragColor = texture2D(frame, at);
}
"""
    }
}
