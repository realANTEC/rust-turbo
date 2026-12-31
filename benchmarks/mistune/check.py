import mistune

render = mistune.create_markdown()
assert render("# A") == "<h1>A</h1>\n"
assert render("**note**") == "<p><strong>note</strong></p>\n"
assert "&lt;" in render("<tag>")

from mistune.util import escape

renderer = mistune.HTMLRenderer()
for enabled in (True, False, True):
    renderer._escape = enabled
    for html in ("", "  ", "  <p>A & B</p>  ", '"東京" & <>\n', "\x1c<&>\x1f", "🚲\u00a0"):
        expected = "<p>" + escape(html.strip()) + "</p>\n" if enabled else html + "\n"
        assert renderer.block_html(html=html) == expected
