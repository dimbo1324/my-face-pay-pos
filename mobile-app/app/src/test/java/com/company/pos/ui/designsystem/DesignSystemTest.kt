package com.company.pos.ui.designsystem

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.assertHeightIsAtLeast
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsNotSelected
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.assertWidthIsAtLeast
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.unit.dp
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.company.pos.testing.TERMINAL_QUALIFIERS
import com.company.pos.testing.TerminalTestHost
import com.company.pos.ui.theme.NightPosColors
import com.company.pos.ui.theme.PosGradients
import com.company.pos.ui.theme.PosTheme
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config

@RunWith(AndroidJUnit4::class)
@Config(qualifiers = TERMINAL_QUALIFIERS)
class DesignSystemTest {
    @get:Rule
    val compose = createComposeRule()

    private val longLabel = "Confirmar el pago con otro medio disponible en el comercio"

    @Test
    fun `a long label stays whole and visible on a narrow button`() {
        compose.setContent {
            TerminalTestHost {
                Column {
                    PrimaryButton(text = longLabel, onClick = {}, modifier = Modifier.width(200.dp).testTag("primary"))
                    SecondaryButton(text = longLabel, onClick = {}, modifier = Modifier.width(200.dp))
                }
            }
        }

        compose.onAllNodesWithTextCount(longLabel, expected = 2)
        compose.onNodeWithTag("primary").assertIsDisplayed().assertHeightIsAtLeast(64.dp)
    }

    @Test
    fun `a disabled call to action keeps its label`() {
        compose.setContent {
            TerminalTestHost {
                PrimaryButton(text = "Cobrar", onClick = {}, enabled = false)
            }
        }

        compose.onNodeWithText("Cobrar").assertIsDisplayed()
    }

    @Test
    fun `segments are touch targets of at least 48 dp and select on tap`() {
        compose.setContent {
            TerminalTestHost {
                var selected by remember { mutableStateOf("A") }

                SegmentedControl(
                    options = listOf("A", "B", "Una opción con un nombre largo"),
                    selected = selected,
                    label = { it },
                    onSelect = { selected = it },
                    modifier = Modifier.width(300.dp).testTag("segments"),
                )
            }
        }

        compose.onNodeWithTag("segments").assertHeightIsAtLeast(48.dp).assertWidthIsAtLeast(300.dp)
        compose.onNodeWithText("B").assertIsNotSelected().performClick()
        compose.onNodeWithText("B").assertIsSelected()
        compose.onNodeWithText("Una opción con un nombre largo").assertIsDisplayed()
    }

    @Test
    fun `the theme provides gradients built from its own colours`() {
        var glow = Color.Unspecified

        compose.setContent {
            PosTheme { glow = PosTheme.gradients.glow }
        }

        assertEquals(NightPosColors.accentDeep, glow)
        assertEquals(NightPosColors.accentDeep, PosGradients(NightPosColors).glow)
    }

    private fun androidx.compose.ui.test.junit4.ComposeContentTestRule.onAllNodesWithTextCount(
        text: String,
        expected: Int,
    ) {
        assertEquals(
            expected,
            onAllNodes(
                androidx.compose.ui.test
                    .hasText(text),
            ).fetchSemanticsNodes().size,
        )
    }
}
