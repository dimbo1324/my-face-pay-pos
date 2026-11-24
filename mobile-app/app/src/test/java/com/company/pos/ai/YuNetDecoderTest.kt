package com.company.pos.ai

import com.company.pos.ai.detector.Letterbox
import com.company.pos.ai.detector.YuNetDecoder
import kotlin.math.ln
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class YuNetDecoderTest {
    private val decoder = YuNetDecoder(scoreThreshold = 0.6f, nmsThreshold = 0.3f)

    private fun emptyHeads(): MutableMap<String, FloatArray> {
        val heads = mutableMapOf<String, FloatArray>()

        for (stride in intArrayOf(8, 16, 32)) {
            val cells = (640 / stride) * (640 / stride)

            heads["cls_$stride"] = FloatArray(cells)
            heads["obj_$stride"] = FloatArray(cells)
            heads["bbox_$stride"] = FloatArray(cells * 4)
            heads["kps_$stride"] = FloatArray(cells * 10)
        }

        return heads
    }

    private fun MutableMap<String, FloatArray>.place(
        stride: Int,
        cell: Int,
        score: Float,
        box: FloatArray,
    ) {
        getValue("cls_$stride")[cell] = score
        getValue("obj_$stride")[cell] = score
        box.copyInto(getValue("bbox_$stride"), cell * 4)
    }

    @Test
    fun `no confident cell means no face`() {
        assertTrue(decoder.decode(emptyHeads()).isEmpty())
    }

    @Test
    fun `a confident cell is decoded to a box and landmarks in input space`() {
        val heads = emptyHeads()

        heads.place(32, cell = 2 * 20 + 3, score = 0.81f, box = floatArrayOf(0.5f, 0.5f, ln(2f), ln(3f)))

        val faces = decoder.decode(heads)

        assertEquals(1, faces.size)

        val face = faces.single()

        assertEquals(0.81f, face.score, 1e-4f)
        assertEquals(80f, face.left, 1e-3f)
        assertEquals(32f, face.top, 1e-3f)
        assertEquals(144f, face.right, 1e-3f)
        assertEquals(128f, face.bottom, 1e-3f)
        assertEquals(96f, face.landmarks[0], 1e-3f)
        assertEquals(64f, face.landmarks[1], 1e-3f)
    }

    @Test
    fun `overlapping detections keep only the strongest`() {
        val heads = emptyHeads()
        val box = floatArrayOf(0.5f, 0.5f, ln(2f), ln(2f))

        heads.place(32, cell = 5 * 20 + 5, score = 0.9f, box = box)
        heads.place(32, cell = 5 * 20 + 6, score = 0.7f, box = box)

        val faces = decoder.decode(heads)

        assertEquals(1, faces.size)
        assertEquals(0.9f, faces.single().score, 1e-4f)
    }

    @Test
    fun `distant detections are both kept`() {
        val heads = emptyHeads()
        val box = floatArrayOf(0.5f, 0.5f, 0f, 0f)

        heads.place(32, cell = 1 * 20 + 1, score = 0.9f, box = box)
        heads.place(32, cell = 15 * 20 + 15, score = 0.8f, box = box)

        assertEquals(2, decoder.decode(heads).size)
    }

    @Test
    fun `exact score threshold keeps a cell and just below drops it`() {
        val heads = emptyHeads()
        val box = floatArrayOf(0.5f, 0.5f, 0f, 0f)

        heads.place(32, cell = 1 * 20 + 1, score = 0.6f, box = box)
        heads.place(32, cell = 10 * 20 + 10, score = 0.599f, box = box)

        val faces = decoder.decode(heads)

        assertEquals(1, faces.size)
        assertEquals(0.6f, faces.single().score, 1e-5f)
    }

    @Test
    fun `overlapping boxes at the exact NMS threshold are both kept, while above is suppressed`() {
        // Stride 32 box [64, 64, 96, 96] (area 1024) contains stride 16 box [72, 72, 88, 88] (area 256): IoU = 0.25.
        val heads = emptyHeads()

        heads.place(32, cell = 2 * 20 + 2, score = 0.9f, box = floatArrayOf(0.5f, 0.5f, 0f, 0f))
        heads.place(16, cell = 4 * 40 + 4, score = 0.8f, box = floatArrayOf(1.0f, 1.0f, 0f, 0f))

        val exactBoundary = YuNetDecoder(scoreThreshold = 0.6f, nmsThreshold = 0.25f).decode(heads)
        val strictlyAbove = YuNetDecoder(scoreThreshold = 0.6f, nmsThreshold = 0.249f).decode(heads)

        assertEquals(2, exactBoundary.size)
        assertEquals(0.9f, exactBoundary[0].score, 1e-5f)
        assertEquals(0.8f, exactBoundary[1].score, 1e-5f)
        assertEquals(1, strictlyAbove.size)
        assertEquals(0.9f, strictlyAbove.single().score, 1e-5f)
    }

    @Test
    fun `out-of-range scores are clamped and detections are sorted highest score first across strides`() {
        val heads = emptyHeads()
        val box = floatArrayOf(0.5f, 0.5f, 0f, 0f)

        heads.place(8, cell = 1 * 80 + 1, score = 0.7f, box = box)
        heads.place(16, cell = 20 * 40 + 20, score = 2.5f, box = box)
        heads.place(32, cell = 18 * 20 + 18, score = -0.9f, box = box)

        val faces = decoder.decode(heads)

        assertEquals(2, faces.size)
        assertEquals(1.0f, faces[0].score, 1e-5f)
        assertEquals(0.7f, faces[1].score, 1e-5f)
    }

    @Test
    fun `a missing head is an error, not an empty result`() {
        val heads = emptyHeads().also { it.remove("kps_16") }

        assertThrows(IllegalArgumentException::class.java) { decoder.decode(heads) }
    }

    @Test
    fun `a head of the wrong size is an error`() {
        val heads = emptyHeads().also { it["cls_8"] = FloatArray(3) }

        assertThrows(IllegalArgumentException::class.java) { decoder.decode(heads) }
    }

    @Test
    fun `the letterbox scales a wide frame by its width and maps back`() {
        val letterbox = Letterbox(sourceWidth = 1280, sourceHeight = 720)

        assertEquals(0.5f, letterbox.scale, 1e-6f)
        assertEquals(640, letterbox.scaledWidth)
        assertEquals(360, letterbox.scaledHeight)
        assertEquals(640f, letterbox.toSource(320f), 1e-4f)
    }

    @Test
    fun `the letterbox scales a portrait frame by its height and keeps minimum dimensions`() {
        val portrait = Letterbox(sourceWidth = 720, sourceHeight = 1280)
        val thin = Letterbox(sourceWidth = 1, sourceHeight = 10_000)

        assertEquals(0.5f, portrait.scale, 1e-6f)
        assertEquals(360, portrait.scaledWidth)
        assertEquals(640, portrait.scaledHeight)
        assertEquals(1, thin.scaledWidth)
        assertEquals(640, thin.scaledHeight)
    }
}
