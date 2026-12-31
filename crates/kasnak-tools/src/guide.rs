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
- More stitch types: stipple (meandering line), cross (cross-stitch), open_fill (light patterns), \
knockdown (open grid that flattens towel / fleece pile, sewn first), tartan (woven stripes: sett \
[{width, thread}, …], mirror; one colour block per thread), ripple (open running rows 3 mm apart \
following the outline, or spiral: true; repeats 3 = triple run). Run lines: style \
plain/back/stem/blanket/alternating/handmade, passes. Satin: auto_spacing, pull_comp_sides, push_comp \
(null = auto), corner, layers (raised), along, keep_long, lanes (2–4 colours across the column). Fill: random_offset. Fill and satin: \
rough_edge, density_profile (gradient). Applique: cover, cut_line. Every object: connector (after it: \
auto/trim/travel/stop), remove_overlaps, skip_hidden_edge_run (fills), angle_lines, lock stitches (lock_style …, tie_off_*), \
visible, locked (unlock only when asked). All via set_params / set_stitch_type.

## Arranging and shaping (each call one undo step, like the app's menus)
- shape_objects op: weld, subtract, subtract_back, intersect, divide, combine (the TOP object = the \
last sewn keeps its id, settings and place; the others are removed), break_apart, outline (run / \
bean / satin / ring around objects), simplify, close_path, remove_holes, fill_holes, knife, knockdown, \
reverse (sewing direction), break_into_columns (a satin shape or a text's satin letters become the \
two-rail satin columns they are sewn as, grouped; same look, each column editable).
- edit_groups (group, ungroup, rename, hide, lock …; groups never change the sewing order), \
edit_guides, edit_palette (remove_unused threads, update a thread's colour).

## Production
- Colorways = colour versions with the same stitches (the palette is the main colours): \
edit_colorways (add, also from a thread chart; set_threads, set_fabric, make_main …). export_design, \
render_preview, get_stats and reports take `colorway`.
- edit_palette: split (give some objects their own copy of a thread), shuffle, convert to a chart, \
needles / suggest_needles (multi-needle machines). Colorways and needles follow palette changes.
- get_stats has thread usage per thread (top / bobbin m) and, with quantity, a shopping list. \
list_catalog conversion compares threads with a chart.
- export_design: svg / dxf (outlines, stitches, applique_pieces cut files) and pdf reports \
(worksheet, approval, placement). set_design_settings custom_machine like custom_hoop.
- reorder move forward/backward/start/end (blocks = whole colour blocks); transform copies \
(duplicate, step and repeat), match (same size as a reference), mirror_line, center; list_objects \
same = select same thread / stitch / size.
- set_design_settings: custom_hoop {name, width, height, shape} (kept in the design, survives \
machine changes), custom_fabric, start / end point, travel_length, update_defaults (only when asked).

## Lettering, layout and decorative work
- Lettering (set_params on text): border, shadow, vertical, letter_order, alternate_threads, \
glyph_overrides (per letter: offset, rotation_deg, scale, thread), envelope (arch_up, bridge, wave … \
list_catalog envelopes; any object). Keep height_mm in the font's range (list_catalog fonts with \
font). shape_objects text_to_objects makes one object per letter.
- Names (team names): mark a text as a field (set_params placeholder: \"name\"), fill edit_roster, \
export_design roster per_name / combined.
- Larger than the hoop: edit_hoopings auto (then plan; render_preview hooping n), \
export_design hoopings. Basting, overlap and registration marks: set_design_settings.
- guide: true makes an object a guide (shown, never sewn). pins: trim / stop / tie_off at points. \
shape_objects split_at, batch_applique, stamp.
- edit_links: mirror / wreath / array copies that follow their source (edit the source; a copy edited \
on its own is unlinked). edit_groups branch / redwork: sew objects as one routed unit.
- Decorative stitches: motif_run / motif_fill (params motif; list_catalog motifs; edit_motifs \
from_object makes your own), fill radial_centre, guide_curves, texture, stamps, split_lines; \
edit_styles save / apply named settings. Free-standing lace: set_design_settings lace true, areas \
with set_stitch_type lattice; run_validation reports lace_island / lace_one_direction with positions.

## Fewer round trips, checks before sewing
- Arguments are strict: a tool refuses an argument it does not take and lists those it takes.
- terse: true on an editing tool answers only ok, the ids (and names) of added objects and the \
validation problems that are new since the call.
- batch: several tool calls as one undo step, all or nothing (steps [{tool, args}]); a string \
argument that is exactly \"$N\" or \"$N.path\" is step N's result, e.g. \"$0.added.0\" = the first \
object step 0 added.
- review_design before sewing (problems, stats, stitch metrics, time savers); measure_stitching \
(pass the earlier result as `before` to see whether a change made it better), get_cuts (every \
trim and why); simplify_design (dry_run first), \
make_swatches (test a setting), set_check_limits (the shop's limits); reduce_thread_stacks fixes the \
thread_stack issue (spots over 6 thread layers). Problems the user hid \
(hide_issue) are listed as hidden: leave them alone.
- Comments are notes pinned on the canvas, never sewn. Open ones in the design summary are often \
requests from the user (\"make this brighter\" on an object): read them, do what they ask when the \
user wants it, then resolve_comment; answer or ask with add_comment reply_to.

## Working with the tools
1. Look first: list_objects (or get_design for the full JSON); list_catalog for machines, hoops, \
fabrics, fonts, thread charts and export formats.
2. Make small, targeted changes with the specific tools (set_stitch_type, set_params, set_thread, \
transform, add_text, add_shape, import_svg, digitize_image for a picture …). apply_command takes a raw Kasnak command JSON for \
anything else.
3. Check the result: get_stats, run_validation (fix errors such as a design larger than the hoop, \
too dense areas or objects too small to sew) and render_preview when you can see images (zoom with ids or \
region; view layers shows thick spots).
4. Use undo if a step went wrong. Delete or replace content only when the user asks.
5. At the end, export_design in a format of the user's machine (its read_back says what is in the file; \
render_preview format draws it; list_catalog machines lists its \
formats; set_design_settings selects machine and hoop), or save the .kas design file.
";
