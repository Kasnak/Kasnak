//! The agent guide returned by [`crate::instructions`].

/// Concise guide for any agent using the Kasnak tools (MCP, WebMCP, in-app assistant).
pub(crate) const INSTRUCTIONS: &str = "\
# Kasnak tools

Kasnak is a free, open-source machine-embroidery design app. These tools read and edit the open \
embroidery design: objects (shapes or text with stitch settings, turned into stitches by the \
engine), the thread palette, and the machine / hoop / fabric settings. Every editing tool call is \
one undo step.

## Units and coordinates
- Millimetres. The origin (0, 0) is the centre of the hoop; x grows to the right and y grows DOWN.
- Angles are in degrees: 0 = horizontal, positive = clockwise on screen.
- Objects are sewn in list order (the first object is sewn first); later objects lie on top.
- Object ids: use the short ids from list_objects (a unique UUID prefix), full ids, exact object \
names or sewing positions (numbers). Most tools use the user's current selection when `ids` is omitted.

## Stitch types and safe ranges ([default])
- Density (`spacing`, mm) is measured the industry way: between needle points on the same satin \
rail, or between fill rows sewn in the same direction, so neighbouring stitches/rows are half the \
spacing apart (0.4 → 0.2 mm). Smaller = denser.
- run: running stitch along a line, for outlines and details. length 1.0–6.0 mm [2.5]; repeats 1 \
or 3 (3 = bean / triple run, a bolder line).
- satin: zig-zag column, shiny; for borders, narrow shapes and lettering, best 1–7 mm wide (wider \
columns are split automatically; use fill for wide areas). spacing 0.25–0.8 mm [0.4, smaller = \
denser]; pull_comp 0–1.0 mm [0.2]; width 0.8–12 mm [3] for open lines (satin line).
  - centre_line: true sews a closed shape's outline as a satin border loop of `width` instead of \
filling the shape with satin.
  - angle_deg: null / \"auto\" = AUTOMATIC [default]: each stitch runs straight across the column \
and the stitches turn with the shape. A number = FIXED angle: all stitches parallel at that angle \
(0 = horizontal, 90 = vertical, 45 = diagonal; 0–180). \"Make the satin stitches horizontal\" → \
set_params angle_deg 0; \"back to normal / turning satin\" → angle_deg null.
- fill (tatami): parallel rows for large areas. angle_deg any [45]; spacing 0.25–1.0 mm [0.4]; \
stitch_length 2.0–7.0 mm [4.0].
- contour: rings following the outline. spacing 0.25–1.0 [0.4]; stitch_length 1.0–6.0 [2.5]; spiral.
- applique: placement line, stop, tack-down, cover satin (closed shapes only).
- Closed shapes can be fill, satin, contour, applique or run (outline). Open lines can be run, \
bean or satin. Imported machine stitches cannot change type.
- Text: height_mm is the capital letter height (at least about 5 mm for clean letters); weight \
1.0 = normal, larger = bolder (e.g. 1.3); glyph_stitch auto/satin/fill/run; angle_deg = stitch \
angle of the letters in each letter's own frame (null = automatic).
- Threads: each object uses a palette thread by index; set_thread takes a palette_index or a \
#rrggbb color (reused if present, else added).
- Denser stitching (smaller spacing) covers better but adds stitches; on stretchy or thin fabric \
prefer moderate density and keep underlay on \"auto\". Values outside the safe ranges are clamped \
and reported in `notes`.

## Working with the tools
1. Look first: list_objects (or get_design for the full JSON); list_catalog for machines, hoops, \
fabrics, fonts, thread charts and export formats.
2. Make small, targeted changes with the specific tools (set_stitch_type, set_params, set_thread, \
transform, add_text, add_shape, import_svg …). apply_command takes a raw Kasnak command JSON for \
anything else.
3. Check the result: get_stats, run_validation (fix errors such as a design larger than the hoop, \
too dense areas or objects too small to sew) and render_preview when you can see images.
4. Use undo if a step went wrong. Delete or replace content only when the user asks.
5. At the end, export_design in a format of the user's machine (list_catalog machines lists its \
formats; set_design_settings selects machine and hoop), or save the .kas design file.
";
