# Kasnak changelog

Every build handed out gets a new version (PLAN.md D-65). The version is shown in Help ▸ About,
in Settings, in Windows' Settings ▸ Apps and in the installer's file name. The minor number goes
up with new features, the last number with fixes. A "+" after the commit in About means the build
was made from uncommitted changes.

## 0.2.0 — 2026-10-27

New workspace layout, from the owner's first test of 0.1.0.

- **Right panel:** only the stitch settings stay there, in named groups that fold open and shut and
  are remembered. Style menu and guide toggle in the panel header. The panel can be hidden (Shift+P).
- **Function panel:** settings of design functions open over the canvas, attached to the right panel;
  the design area never moves and stays clickable. Collapse to a tab and reopen (Shift+Y). In it:
  linked copies (mirror / wreath / array), motif from a line, envelope, styles, element library,
  add frame, monogram designer, save element, outline / divide / simplify / fill holes / step and
  repeat, image to embroidery, hooping, name list, font converter.
- **Selection bar** above the selected object for decorating; **position and size** in the bar under
  the canvas; **trim / stop / entry / exit / pins** in the sewing-order strip.
- **Fixes:** making mirror / wreath copies now shows their settings at once and keeps the original
  selected; the side panel no longer jumps to the top; buttons keep their layout; undo labels in
  Turkish.
- **Installer:** installs for all users in `C:\Program Files\Kasnak` (one Windows permission prompt).
- **Versions:** About dialog with version, build date and commit.

## 0.1.0 — 2026-10-18 … 2026-10-25

First builds: waves K1–K5 of the tools catalogue (257 of 293 tools), lettering with 10 fonts and
the Outline stitch, team names, multi-hooping, linked copies, motifs and patterned fills, lace,
original ornaments, frames and monograms, PDF reports, AI assistant and MCP tools, Kasnak Web.
