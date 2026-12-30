# What the phone and tablet apps can do, and what tests it

One line for every command, tool, panel, window, lesson, language and file format, taken from the app itself:
`packages/ui/src/AppCoverage.test.ts` fails when something new has no line here. The last column names the files in
`scenarios/` that use it, or says why nothing does.

| What | Name | Tested in |
|---|---|---|
| `command file.new` | New | commands-app |
| `command file.newTab` | New tab | commands-app |
| `command file.open` | Open… | files |
| `command file.import` | Import SVG or machine file… | files |
| `command file.importImage` | Image to embroidery… | commands-app |
| `command file.addBackdrop` | Add tracing image… | commands-app |
| `command file.save` | Save | files |
| `command file.saveAs` | Save As… | commands-app |
| `command file.closeTab` | Close tab | files |
| `command file.export` | Export machine file… | files |
| `command file.exportPng` | Export PNG picture… | files |
| `command edit.undo` | Undo | commands-edit |
| `command edit.redo` | Redo | commands-edit |
| `command edit.cut` | Cut | commands-edit |
| `command edit.copy` | Copy | commands-edit |
| `command edit.paste` | Paste | commands-edit |
| `command edit.pasteInPlace` | Paste in place | commands-edit |
| `command edit.duplicate` | Duplicate | commands-app |
| `command edit.delete` | Delete | journeys |
| `command edit.addBorder` | Add satin border | commands-edit |
| `command edit.addHole` | Add hole | commands-edit |
| `command edit.reshape` | Reshape | commands-edit |
| `command edit.addText` | Add text | commands-app |
| `command edit.addShape` | Add shape at centre | commands-app |
| `command edit.selectAll` | Select all | commands-app |
| `command edit.deselect` | Deselect | commands-app |
| `command edit.autoSequence` | Auto-sequence | commands-edit |
| `command arrange.left` | Align left | commands-edit |
| `command arrange.hcenter` | Align centres horizontally | commands-edit |
| `command arrange.right` | Align right | commands-edit |
| `command arrange.top` | Align top | commands-edit |
| `command arrange.vcenter` | Align centres vertically | commands-edit |
| `command arrange.bottom` | Align bottom | commands-edit |
| `command arrange.distributeH` | Distribute horizontally | commands-edit |
| `command arrange.distributeV` | Distribute vertically | commands-edit |
| `command view.finalLook` | Final look | commands-app |
| `command view.productPreview` | Preview on product | commands-app |
| `command view.nextTab` | Next tab | commands-app |
| `command view.prevTab` | Previous tab | commands-app |
| `command view.zoomIn` | Zoom in | commands-app |
| `command view.zoomOut` | Zoom out | commands-app |
| `command view.fit` | Zoom to fit | commands-app |
| `command view.zoom100` | Actual size (100 %) | commands-app |
| `command view.zoomSelection` | Zoom to selection | commands-app |
| `command view.simulator` | Sew-out simulator | commands-app |
| `command view.grid` | Grid | commands-app |
| `command view.rulers` | Rulers | commands-app |
| `command view.jumps` | Show jumps | commands-app |
| `command view.realistic` | Realistic thread | commands-app |
| `command view.sequence` | Sewing order panel | commands-app |
| `command view.ai` | AI assistant | not: the phone app and the web app have no assistant (engine.ai is null) |
| `command tool.select` | Select and move | commands-app |
| `command tool.hand` | Pan (hand) | commands-app |
| `command tool.rect` | Rectangle | commands-app |
| `command tool.ellipse` | Ellipse | commands-app |
| `command tool.polygon` | Polygon | commands-app |
| `command tool.star` | Star | commands-app |
| `command tool.line` | Line | commands-app |
| `command tool.pen` | Pen (curves) | commands-app |
| `command tool.freehand` | Freehand | commands-app |
| `command tool.satin` | Satin line | commands-app |
| `command tool.text` | Text | commands-app |
| `command tool.nodes` | Reshape | commands-app |
| `command tool.measure` | Measure | commands-app |
| `command tool.column` | Satin column (two rails) | commands-app |
| `command tool.closedShape` | Closed shape (points) | commands-app |
| `command tool.openShape` | Open shape (points) | commands-app |
| `command tool.hole` | Fill with holes | commands-app |
| `command tool.manual` | Manual stitches | commands-app |
| `command tool.applique` | Appliqué | commands-app |
| `command tool.region` | Digitize region | commands-app |
| `command tool.ring` | Ring | commands-app |
| `command tool.knife` | Knife | commands-app |
| `command tool.eyedropper` | Eyedropper | commands-app |
| `command tool.angleLines` | Angle lines | commands-app |
| `command arrange.mirrorLine` | Mirror across a line | tools |
| `command view.previous` | Previous view | commands-app |
| `command view.zoomHoop` | Zoom to hoop | commands-app |
| `command view.snap` | Snapping on / off | commands-app |
| `command view.centreGuides` | Add centre guides | commands-app |
| `command view.clearGuides` | Remove all guides | commands-app |
| `command view.trueSize` | Calibrate true size… | commands-app |
| `command help.palette` | Command palette | commands-app |
| `command help.shortcuts` | Keyboard shortcuts | commands-app |
| `command help.settings` | Settings | commands-app |
| `command help.welcome` | Welcome & templates | commands-app |
| `command help.lessons` | Lessons for beginners | commands-app |
| `command help.website` | Kasnak website | commands-app |
| `command help.reportProblem` | Report a problem… | commands-app |
| `command help.about` | About Kasnak | commands-app |
| `command arrange.group` | Group | commands-edit |
| `command arrange.ungroup` | Ungroup | commands-edit |
| `command arrange.orderForward` | Sew one step later | commands-edit |
| `command arrange.orderBackward` | Sew one step earlier | commands-edit |
| `command arrange.orderEnd` | Sew last | commands-edit |
| `command arrange.orderStart` | Sew first | journeys |
| `command arrange.blockForward` | Colour block one step later | commands-edit |
| `command arrange.blockBackward` | Colour block one step earlier | commands-edit |
| `command arrange.blockEnd` | Colour block last | commands-edit |
| `command arrange.blockStart` | Colour block first | commands-edit |
| `command arrange.clickOrder` | Sew in click order… | commands-edit |
| `command arrange.clickOrderCancel` | Cancel the click order | commands-edit |
| `command arrange.sameWidth` | Make same width | commands-edit |
| `command arrange.sameHeight` | Make same height | commands-edit |
| `command arrange.sameSize` | Make same size | commands-edit |
| `command arrange.rotateToFit` | Rotate the design to fit the hoop | commands-edit |
| `command shape.weld` | Weld (join shapes) | commands-edit |
| `command shape.subtract` | Cut the top shape out of the others | commands-edit |
| `command shape.subtractBack` | Cut the others out of the top shape | commands-edit |
| `command shape.intersect` | Keep only the overlap | commands-edit |
| `command shape.divide` | Divide overlaps… | commands-edit |
| `command shape.combine` | Combine into one object | commands-edit |
| `command shape.breakApart` | Break apart | commands-edit |
| `command shape.outline` | Outline / offset… | commands-edit |
| `command shape.closeStraight` | Close path (straight) | commands-edit |
| `command shape.closeSmooth` | Close path (smooth) | commands-edit |
| `command shape.simplify` | Simplify… | commands-edit |
| `command shape.removeHoles` | Remove holes | commands-edit |
| `command shape.fillHoles` | Fill holes as new objects… | commands-edit |
| `command shape.knockdown` | Add knockdown under the selection | commands-edit |
| `command edit.selectSameThread` | Select same thread | commands-edit |
| `command edit.selectSameStitch` | Select same stitch type | commands-edit |
| `command edit.selectSameSize` | Select similar size | commands-edit |
| `command edit.selectNext` | Select next in sewing order | commands-edit |
| `command edit.selectPrevious` | Select previous in sewing order | commands-edit |
| `command edit.extendNext` | Add the next in sewing order to the selection | commands-edit |
| `command edit.extendPrevious` | Add the previous in sewing order to the selection | commands-edit |
| `command edit.showAll` | Show all objects | commands-edit |
| `command edit.unlockAll` | Unlock all objects | commands-edit |
| `command edit.hideUnselected` | Hide unselected objects | commands-edit |
| `command edit.copySettings` | Copy stitch settings | commands-edit |
| `command edit.pasteSettings` | Paste stitch settings | commands-edit |
| `command edit.stepRepeat` | Step and repeat… | commands-edit |
| `command edit.pasteImage` | Paste image… | commands-edit |
| `command edit.removeUnusedThreads` | Remove unused threads | commands-edit |
| `command view.hideUnusedThreads` | Hide unused threads | commands-app |
| `command view.soloThread` | Show only this thread | commands-app |
| `command view.soloOff` | Show all threads | commands-app |
| `command view.history` | History panel | commands-app |
| `command view.show.stitches` | Stitches | commands-app |
| `command view.show.outlines` | Outlines | commands-app |
| `command view.show.needlePoints` | Needle points | commands-app |
| `command view.show.markers` | Trims, stops and thread changes | commands-app |
| `command view.show.threadLook` | Thread look | commands-app |
| `command view.show.density` | Density map | commands-app |
| `command view.garment` | Garment underlay | commands-app |
| `command help.context` | Help for this tool or panel | commands-app |
| `command help.customiseKeys` | Customise shortcuts | commands-app |
| `command view.uiLarger` | Larger interface | commands-app |
| `command view.uiSmaller` | Smaller interface | commands-app |
| `command view.touch` | Large touch targets | commands-app |
| `command view.showFilters` | Display filters | commands-app |
| `command view.units.mm` | Units: millimetres | commands-app |
| `command view.units.cm` | Units: centimetres | commands-app |
| `command view.units.in` | Units: decimal inches | commands-app |
| `command view.units.inFrac` | Units: inch fractions | commands-app |
| `command edit.updateDefaults` | Update design to current stitch defaults | commands-edit |
| `command edit.connector.auto` | After the selection: automatic connection | commands-edit |
| `command edit.connector.trim` | After the selection: trim the thread | commands-edit |
| `command edit.connector.travel` | After the selection: travel without trimming | commands-edit |
| `command edit.connector.stop` | After the selection: machine stop | commands-edit |
| `command edit.removeHiddenStitching` | Remove hidden stitching on/off (selection) | commands-edit |
| `command edit.skipHiddenEdgeRun` | Skip hidden edge runs on/off (selection) | commands-edit |
| `command edit.clearAngleLines` | Clear angle lines | commands-edit |
| `command file.saveAsTemplate` | Save as template… | commands-app |
| `command file.newFromTemplate` | New from template… | commands-app |
| `command file.importOptions` | Machine-file import options… | files |
| `command file.backupLibrary` | Export my Kasnak library… | commands-app |
| `command file.restoreLibrary` | Restore my Kasnak library… | commands-app |
| `command file.report` | Print / PDF… | files |
| `command file.exportSet` | Export set (machine file, worksheet, picture) | files |
| `command file.exportVector` | Export outlines (SVG / DXF)… | files |
| `command file.exportHistory` | Recent exports… | files |
| `command file.shoppingList` | Thread shopping list… | files |
| `command view.colorway.next` | Next colourway | commands-app |
| `command view.colorway.prev` | Previous colourway | commands-app |
| `command view.colorway.main` | Show the main colours | commands-app |
| `command edit.addColorway` | Add colourway | commands-app |
| `command edit.shuffleColours` | Shuffle colours | commands-edit |
| `command edit.suggestPalette` | Suggest a palette (assistant) | not: the phone app and the web app have no assistant (engine.ai is null) |
| `command edit.splitThread` | Give the selection its own thread | commands-edit |
| `command edit.needleMap` | Needle map… | commands-edit |
| `command edit.threadCharts` | My thread charts… | commands-edit |
| `command edit.convertCharts` | Thread conversion table… | commands-edit |
| `command edit.addToStash` | Add the design’s threads to my stash | commands-edit |
| `command edit.reverseDirection` | Reverse sewing direction | commands-edit |
| `command edit.useAsDefault` | Use as default for new objects of this stitch type | commands-edit |
| `command edit.aiImprove` | Ask AI to improve the digitized regions | not: the phone app and the web app have no assistant (engine.ai is null) |
| `command file.cutFiles` | Appliqué cut files (SVG / DXF)… | files |
| `command arrange.hooping` | Hooping mode | commands-edit |
| `command arrange.hoopingSplit` | Split over several hoopings | commands-edit |
| `command arrange.hoopingAuto` | Auto layout hoopings | commands-app |
| `command arrange.hoopingRepeat` | Repeat hoopings for a border… | commands-edit |
| `command file.exportHoopings` | Export one file per hooping… | commands-app |
| `command view.hoopTemplate` | Show the hoop template grid | commands-app |
| `command edit.adjustLetters` | Adjust letters | commands-edit |
| `command edit.resetLetters` | Reset all letters | commands-edit |
| `command edit.envelope` | Envelope (arch, bridge, perspective…) | tools |
| `command edit.chooseFont` | Choose font… | commands-edit |
| `command edit.insertSymbol` | Insert symbol… | commands-edit |
| `command edit.textToObjects` | Convert text to objects | commands-edit |
| `command edit.toggleGuide` | Make guide / make stitched | commands-edit |
| `command file.roster` | Name list (team names)… | files |
| `command arrange.mirrorSymmetry` | Mirror symmetry | commands-edit |
| `command arrange.wreath` | Wreath / kaleidoscope | commands-edit |
| `command arrange.array` | Array (rows × columns) | commands-edit |
| `command arrange.removeDecoration` | Remove decoration | commands-edit |
| `command arrange.unlink` | Unlink copies | commands-edit |
| `command arrange.selectLinked` | Select linked copies | commands-edit |
| `command arrange.branch` | Branch selected | commands-edit |
| `command arrange.redwork` | Redwork route | commands-edit |
| `command arrange.unbranch` | Remove branching | commands-edit |
| `command edit.radialFill` | Radial fill | commands-edit |
| `command tool.guideCurves` | Guide curves | commands-app |
| `command tool.splitLines` | Split lines | commands-app |
| `command tool.stamp` | Stamp | commands-app |
| `command edit.stampSelection` | Stamp the selection into the fill | commands-edit |
| `command edit.blendColours` | Blend two colours | commands-edit |
| `command edit.makeMotif` | Make motif from selection | commands-edit |
| `command edit.makePattern` | Make fill pattern from selection | commands-edit |
| `command edit.batchApplique` | Batch appliqués | commands-edit |
| `command edit.laceMode` | Free-standing lace mode | commands-edit |
| `command edit.saveStyle` | Save as style… | commands-edit |
| `command edit.styles` | Stitch styles… | commands-edit |
| `command file.hoopingSheet` | Print hooping order sheet… | commands-app |
| `command view.simTrim` | Insert trim at the needle | commands-app |
| `command view.simStop` | Stop at the needle | commands-app |
| `command view.simTieOff` | Tie off at the needle | commands-app |
| `command view.simSplit` | Split object at the needle | commands-app |
| `command arrange.elements` | Element library | commands-app |
| `command arrange.addFrame` | Add frame… | commands-edit |
| `command arrange.monogram` | Monogram… | commands-edit |
| `command arrange.saveElement` | Save selection as element… | commands-edit |
| `command elements.key1` | Insert element on key 1 | commands-app |
| `command elements.key2` | Insert element on key 2 | commands-app |
| `command elements.key3` | Insert element on key 3 | commands-app |
| `command elements.key4` | Insert element on key 4 | commands-app |
| `command elements.key5` | Insert element on key 5 | commands-app |
| `command elements.key6` | Insert element on key 6 | commands-app |
| `command elements.key7` | Insert element on key 7 | commands-app |
| `command elements.key8` | Insert element on key 8 | commands-app |
| `command elements.key9` | Insert element on key 9 | commands-app |
| `command elements.key0` | Insert element on key 0 | commands-app |
| `command view.toggleProperties` | Show / hide the properties panel | commands-app |
| `command view.toggleFunctionPanel` | Show / hide the function panel | commands-app |
| `command view.issues` | Go through the issues | commands-app |
| `command view.smartGuides` | Smart guides | commands-app |
| `command tool.addPoint` | Add point | commands-app |
| `command tool.deletePoint` | Delete point | commands-app |
| `command tool.convertPoint` | Convert point | commands-app |
| `command tool.fillBrush` | Fill brush | commands-app |
| `command tool.smoothBrush` | Smooth brush | commands-app |
| `command tool.pathEraser` | Path eraser | commands-app |
| `command tool.joinBrush` | Join brush | commands-app |
| `command tool.shapeBuilder` | Shape builder | commands-app |
| `command shape.roundCorners` | Round corners… | commands-edit |
| `command edit.transformAgain` | Transform again | commands-edit |
| `command edit.resetRotationCentre` | Rotation centre back to the middle | commands-edit |
| `command shape.breakColumns` | Break into columns | commands-edit |
| `command tool.comment` | Comment | commands-app |
| `command view.comments` | Show or hide comments | commands-app |
| `tool select` | Select and move | tools |
| `tool hand` | Pan (hand) | tools |
| `tool rect` | Rectangle | tools |
| `tool ellipse` | Ellipse | tools |
| `tool polygon` | Polygon | tools |
| `tool star` | Star | tools |
| `tool line` | Line | tools |
| `tool pen` | Pen (curves) | tools |
| `tool freehand` | Freehand | tools |
| `tool satin` | Satin line | tools |
| `tool text` | Text | tools |
| `tool nodes` | Reshape | tools |
| `tool measure` | Measure | tools |
| `tool column` | Satin column (two rails) | tools |
| `tool hole` | Fill with holes | tools |
| `tool manual` | Manual stitches | tools |
| `tool applique` | Appliqué | tools |
| `tool region` | Digitize region | tools |
| `tool closedShape` | Closed shape (points) | tools |
| `tool openShape` | Open shape (points) | tools |
| `tool ring` | Ring | tools |
| `tool knife` | Knife | tools |
| `tool eyedropper` | Eyedropper | tools |
| `tool angleLines` | Angle lines | tools |
| `tool mirror` | Mirror across a line | tools |
| `tool letters` | Adjust letters | tools |
| `tool envelope` | Envelope | tools |
| `tool guideCurves` | Guide curves | tools |
| `tool splitLines` | Split lines | tools |
| `tool stamp` | Stamp | tools |
| `tool fillBrush` | Fill brush | tools |
| `tool smoothBrush` | Smooth brush | tools |
| `tool pathEraser` | Path eraser | tools |
| `tool joinBrush` | Join brush | tools |
| `tool shapeBuilder` | Shape builder | tools |
| `tool comment` | Comment | tools |
| `panel design.general` |  | panels |
| `panel design.machine` |  | panels |
| `panel design.fabric` |  | panels |
| `panel design.backdrop` |  | panels |
| `panel design.newStitch` |  | panels |
| `panel design.decor` |  | panels |
| `panel design.palette` |  | panels |
| `panel design.usage` |  | panels |
| `panel design.units` |  | panels |
| `panel advanced` |  | panels |
| `panel effects` |  | panels |
| `panel text` |  | panels |
| `panel stitch` |  | panels |
| `panel underlay` |  | panels |
| `panel locks` |  | panels |
| `window export` |  | files |
| `window exportPng` |  | files |
| `window about` |  | windows |
| `window svgImport` |  | files |
| `window settings` |  | windows |
| `window aiProviders` |  | not: the phone app and the web app have no assistant (engine.ai is null) |
| `window aiConsent` |  | not: the phone app and the web app have no assistant (engine.ai is null) |
| `window unsaved` |  | files |
| `window recovery` |  | windows |
| `window welcome` |  | windows |
| `window commandPalette` |  | windows |
| `window shortcuts` |  | windows |
| `window emb` |  | files |
| `window imageDrop` |  | windows |
| `window finalLook` |  | windows |
| `window production` |  | files |
| `window library` |  | files |
| `lesson first` | Your first design | lessons |
| `lesson shapes` | Shapes and fills | lessons |
| `lesson picture` | From a picture | lessons |
| `lesson fabric` | Getting it on fabric | lessons |
| `language en` | English | languages |
| `language tr` | Türkçe | languages |
| `language de` | Deutsch | languages |
| `language es` | Español | languages |
| `language fr` | Français | languages |
| `language zh-Hans` | 中文（简体） | languages |
| `language zh-Hant` | 中文（繁體） | languages |
| `language ja` | 日本語 | languages |
| `language ko` | 한국어 | languages |
| `language ru` | Русский | languages |
| `language uk` | Українська | languages |
| `language el` | Ελληνικά | languages |
| `language vi` | Tiếng Việt | languages |
| `language ar` | العربية | languages |
| `language he` | עברית | languages |
| `language hi` | हिन्दी | languages |
| `language th` | ไทย | languages |
| `import dst` |  | files |
| `export dst` |  | files |
| `import vp3` |  | files |
| `export vp3` |  | files |
| `import pes` |  | files |
| `export pes` |  | files |
| `import jef` |  | files |
| `export jef` |  | files |
| `import exp` |  | files |
| `export exp` |  | files |
| `import tap` |  | files |
| `export tap` |  | files |
| `import sew` |  | files |
| `import u01` |  | files |
