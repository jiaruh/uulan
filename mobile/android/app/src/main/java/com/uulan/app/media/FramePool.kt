package com.uulan.app.media

/**
 * Reuses frame arrays between the receive thread ([obtain]) and the decoder's feeder thread
 * ([recycle]), so a stream of 100 KB+ frames doesn't allocate (in ART's large-object space) per
 * frame. Arrays grow in 64 KB steps so that similar frames fit the same array.
 */
internal class FramePool(private val keep: Int = 8) {
    private val free = ArrayList<ByteArray>(keep)

    fun obtain(size: Int): ByteArray {
        synchronized(free) {
            for (i in free.indices.reversed()) {
                if (free[i].size >= size) return free.removeAt(i)
            }
        }
        return ByteArray(roundUp(size))
    }

    fun recycle(array: ByteArray) {
        synchronized(free) {
            if (free.size < keep) {
                free.add(array)
            } else {
                // Full: replace the smallest, so the pool ends up holding the larger arrays.
                val smallest = free.indices.minByOrNull { free[it].size } ?: return
                if (free[smallest].size < array.size) free[smallest] = array
            }
        }
    }

    private companion object {
        const val STEP = 64 * 1024

        fun roundUp(size: Int): Int = ((size.coerceAtLeast(1) + STEP - 1) / STEP) * STEP
    }
}
