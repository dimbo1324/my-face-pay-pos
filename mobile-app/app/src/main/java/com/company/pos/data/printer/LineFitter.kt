package com.company.pos.data.printer

/**
 * Fits one line of text to the paper: splits it at spaces into lines no wider than [width], and
 * centres a line by leading spaces, because the printer canvas draws every line from the left
 * edge. A single word wider than the paper stays whole; the printer cuts it.
 */
class LineFitter(
    private val width: Float,
    private val measure: (String) -> Float,
) {
    fun wrap(text: String): List<String> {
        val lines = mutableListOf<String>()
        var current = ""

        for (word in text.split(' ').filter(String::isNotEmpty)) {
            val candidate = if (current.isEmpty()) word else "$current $word"

            if (current.isNotEmpty() && measure(candidate) > width) {
                lines += current
                current = word
            } else {
                current = candidate
            }
        }

        if (current.isNotEmpty() || lines.isEmpty()) lines += current

        return lines
    }

    fun center(line: String): String {
        val space = measure(" ")
        val free = width - measure(line)

        if (space <= 0f || free <= 0f) return line

        return " ".repeat((free / 2f / space).toInt()) + line
    }
}
