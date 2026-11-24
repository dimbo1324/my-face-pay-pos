package com.company.pos.ai

import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test

class PrimaryFacePolicyTest {
    private val policy = PrimaryFacePolicy()

    /** A square face of [side] pixels centred on ([x], [y]). */
    private fun face(
        x: Float,
        y: Float,
        side: Float,
    ) = FaceRegion(x - side / 2, y - side / 2, x + side / 2, y + side / 2)

    @Test
    fun `an empty frame has no face`() {
        assertEquals(FaceSelection.NoFace, policy.choose(emptyList()))
    }

    @Test
    fun `a box with no area is not a face`() {
        assertEquals(FaceSelection.NoFace, policy.choose(listOf(FaceRegion(10f, 10f, 10f, 50f))))
    }

    @Test
    fun `a single face is the customer`() {
        assertEquals(FaceSelection.Single(0), policy.choose(listOf(face(320f, 240f, 200f))))
    }

    @Test
    fun `the largest face is chosen whatever its position in the list`() {
        val faces = listOf(face(100f, 100f, 60f), face(320f, 240f, 220f), face(560f, 100f, 50f))

        assertEquals(FaceSelection.Single(1), policy.choose(faces))
    }

    @Test
    fun `a second face nearly as large refuses the frame, even if it is the more confident one`() {
        // The customer at 200 pixels, the person behind at 150: 56 percent of the area.
        val faces = listOf(face(320f, 240f, 200f), face(520f, 200f, 150f))

        assertEquals(FaceSelection.SeveralPeople, policy.choose(faces))
    }

    @Test
    fun `the limit of a second person is 40 percent of the area of the largest face`() {
        val largest = face(320f, 240f, 200f)
        val justAbove = face(520f, 200f, 200f * kotlin.math.sqrt(0.41f))
        val justBelow = face(520f, 200f, 200f * kotlin.math.sqrt(0.39f))

        assertEquals(FaceSelection.SeveralPeople, policy.choose(listOf(largest, justAbove)))
        assertEquals(FaceSelection.Single(0), policy.choose(listOf(largest, justBelow)))
    }

    @Test
    fun `a small face far away is ignored`() {
        // 60 pixels against 200: 9 percent of the area.
        val faces = listOf(face(320f, 240f, 200f), face(560f, 120f, 60f))

        assertEquals(FaceSelection.Single(0), policy.choose(faces))
    }

    @Test
    fun `three faces with only one large are still the large one`() {
        val faces = listOf(face(60f, 60f, 40f), face(320f, 240f, 200f), face(580f, 60f, 45f))

        assertEquals(FaceSelection.Single(1), policy.choose(faces))
    }

    @Test
    fun `two equal faces refuse the frame`() {
        assertEquals(
            FaceSelection.SeveralPeople,
            policy.choose(listOf(face(200f, 240f, 180f), face(440f, 240f, 180f))),
        )
    }

    @Test
    fun `a second face at the exact ratio threshold refuses the frame`() {
        val exact = PrimaryFacePolicy(otherFaceRatio = 0.25f)
        val largest = FaceRegion(0f, 0f, 200f, 200f)
        val exactQuarter = FaceRegion(300f, 0f, 400f, 100f)
        val justBelowQuarter = FaceRegion(300f, 0f, 399f, 100f)

        assertEquals(FaceSelection.SeveralPeople, exact.choose(listOf(largest, exactQuarter)))
        assertEquals(FaceSelection.Single(0), exact.choose(listOf(largest, justBelowQuarter)))
    }

    @Test
    fun `inverted and non-finite boxes are ignored without shifting the chosen index`() {
        val faces =
            listOf(
                FaceRegion(100f, 100f, 50f, 200f),
                FaceRegion(Float.NaN, 0f, 200f, 200f),
                face(320f, 240f, 200f),
                face(60f, 60f, 50f),
            )

        assertEquals(FaceSelection.Single(2), policy.choose(faces))
        assertEquals(
            FaceSelection.NoFace,
            policy.choose(listOf(FaceRegion(50f, 50f, 10f, 10f), FaceRegion(Float.NaN, 0f, 100f, 100f))),
        )
    }

    @Test
    fun `a ratio of one allows any strictly smaller face and still refuses equal faces`() {
        val strict = PrimaryFacePolicy(otherFaceRatio = 1f)

        assertEquals(
            FaceSelection.Single(0),
            strict.choose(listOf(face(200f, 240f, 200f), face(440f, 240f, 199f))),
        )
        assertEquals(
            FaceSelection.SeveralPeople,
            strict.choose(listOf(face(200f, 240f, 200f), face(440f, 240f, 200f))),
        )
    }

    @Test
    fun `the ratio must be above zero and at most one`() {
        assertThrows(IllegalArgumentException::class.java) { PrimaryFacePolicy(0f) }
        assertThrows(IllegalArgumentException::class.java) { PrimaryFacePolicy(-0.2f) }
        assertThrows(IllegalArgumentException::class.java) { PrimaryFacePolicy(1.2f) }
        assertThrows(IllegalArgumentException::class.java) { PrimaryFacePolicy(Float.NaN) }
        assertThrows(IllegalArgumentException::class.java) { PrimaryFacePolicy(Float.POSITIVE_INFINITY) }
        assertThrows(IllegalArgumentException::class.java) { PrimaryFacePolicy(Float.NEGATIVE_INFINITY) }
    }
}
