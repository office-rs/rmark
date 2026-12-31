//! `to_markdown` unit tests (appendix G-4): the tag subset, pinned exactly.

use crate::to_markdown;

#[test]
fn paragraphs_headings_and_inline_marks() {
    let html = "<p>a<br>b</p><h2>t</h2><p><strong>b</strong> <em>i</em> <code>c</code> \
                <del>d</del> <a href=\"u\" title=\"t\">l</a></p>";
    assert_eq!(
        to_markdown(html),
        "a\\\nb\n\n## t\n\n**b** *i* `c` ~~d~~ [l](u \"t\")"
    );
}

#[test]
fn nested_lists_and_start_attribute() {
    let html = "<ul><li>a<ul><li>b</li></ul></li><li>c</li></ul>\
                <ol start=\"3\"><li>x</li><li>y</li></ol>";
    assert_eq!(to_markdown(html), "- a\n  - b\n- c\n\n3. x\n4. y");
}

#[test]
fn fenced_code_with_language_and_backtick_fence() {
    // The fence is one longer than the content's longest backtick run (the
    // Plan E rule), so a triple-backtick inside forces a four-backtick
    // fence; `class="language-x"` annotates the fence.
    let html = "<pre><code class=\"language-rust\">let s = \"```\";</code></pre>";
    assert_eq!(to_markdown(html), "````rust\nlet s = \"```\";\n````");
    assert_eq!(
        to_markdown("<pre><code>plain</code></pre>"),
        "```\nplain\n```"
    );
}

#[test]
fn blockquote_image_hr_and_table() {
    assert_eq!(
        to_markdown("<blockquote><p>q1</p><p>q2</p></blockquote>"),
        "> q1\n>\n> q2"
    );
    assert_eq!(
        to_markdown("<p><img src=\"pic.png\" alt=\"alt text\"></p>"),
        "![alt text](pic.png)"
    );
    assert_eq!(to_markdown("<hr>"), "---");
    assert_eq!(
        to_markdown(
            "<table><thead><tr><th>a</th><th>b</th></tr></thead>\
             <tbody><tr><td>1</td><td>2</td></tr></tbody></table>"
        ),
        "| a | b |\n| --- | --- |\n| 1 | 2 |"
    );
    // No thead: the first body row becomes the header. A raw pipe in a
    // cell is escaped so the column structure survives the round trip.
    assert_eq!(
        to_markdown("<table><tr><td>x</td><td>p|q</td></tr><tr><td>1</td><td>2</td></tr></table>"),
        "| x | p\\|q |\n| --- | --- |\n| 1 | 2 |"
    );
}

#[test]
fn unknown_elements_become_text_and_entities_decode() {
    // `div` is transparent, `font` is not in the subset: text only, with
    // the entity decoded by the parser.
    assert_eq!(to_markdown("<div><font>x &amp; y</font></div>"), "x & y");
}

#[test]
fn plain_text_passthrough_is_escaped() {
    // The markdown differs from the plain text (the component compares the
    // two and would keep `text` here only if they matched); rendering the
    // markdown yields the literal `a*b`, which is the point.
    assert_eq!(to_markdown("<p>a*b</p>"), "a\\*b");
}

#[test]
fn empty_and_whitespace_only_inputs_are_empty() {
    assert_eq!(to_markdown(""), "");
    assert_eq!(to_markdown("   "), "");
    assert_eq!(to_markdown("<p></p>"), "");
    assert_eq!(to_markdown("<p> </p>"), "");
    // Dropped elements leave no visible text, so the result is empty and
    // the component falls back to the plain-text flavor.
    assert_eq!(to_markdown("<script>alert(1)</script>"), "");
}

/// Boundary whitespace survives OUTSIDE the delimiters (final review):
/// trimming the core in place turned `<strong>a </strong>b` into
/// `**a**b`, which renders as "ab" — a visible character lost from the
/// pasted content. The spaces now wrap around the run.
#[test]
fn boundary_whitespace_moves_outside_the_delimiters() {
    assert_eq!(to_markdown("<p><strong>a </strong>b</p>"), "**a** b");
    assert_eq!(to_markdown("<p>x<em> y</em></p>"), "x *y*");
    // Every boundary space is kept — the pasted source's whitespace
    // survives verbatim (`a ` + ` b ` + ` c`).
    assert_eq!(to_markdown("<p>a <del> b </del> c</p>"), "a  ~~b~~  c");
    // A mark wrapping only whitespace has no core: the whitespace stays
    // (it is text, and dropping it would lose a separator).
    assert_eq!(to_markdown("<p>x<strong> </strong>y</p>"), "x y");
}

/// Transparent blocks are paragraph boundaries (final review): the
/// transparent arm used to share the surrounding pending, merging
/// `x<div>y</div>` into one `xy` paragraph.
#[test]
fn transparent_blocks_isolate_adjacent_paragraphs() {
    assert_eq!(to_markdown("x<div>y</div>"), "x\n\ny");
    assert_eq!(to_markdown("<div><div>a</div>b</div>"), "a\n\nb");
    // The pre-existing transparent shape is unchanged.
    assert_eq!(to_markdown("<div><font>x &amp; y</font></div>"), "x & y");
}
