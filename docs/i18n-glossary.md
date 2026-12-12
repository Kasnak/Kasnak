# Translation glossary (German, Spanish, French — beta)

Kasnak's German, Spanish and French interface texts were machine-made (December 2026) and are
marked **beta** in Settings ▸ Language. This page holds the terms every translation uses, so a
native speaker can correct a term once here and then in the language's files.

- Strings: `packages/ui/src/i18n/<lang>/` — `index.ts` (main texts, mirrors `i18n/en.ts`) and one
  file per feature module (mirrors `<module>/i18n.ts`). English (`en.ts`) is the source; Turkish
  (`tr.ts`) is the other complete translation.
- A test (`packages/ui/src/i18n/i18n.test.ts`) checks that every language has exactly the English
  keys and the same `{{placeholders}}`. A key missing at runtime shows the English text.
- Kept as they are in every language: the name **Kasnak** (and Kasnak Web), file formats (DST, PES,
  VP3, JEF, EXP, SVG, PNG, CSV, TTF, OTF), MCP / WebMCP, Claude Desktop, AGPL-3.0, units (mm, in, %),
  key names in shortcuts (Ctrl, Shift, Alt, Cmd, Enter, Esc, Space, Tab, Delete, Backspace) and the
  symbols `…`, `·`, `→`, `↔`, `×`.
- Corrections: open an issue or a pull request that changes this page and the strings together.

## German (Deutsch, `de`)

Formal "Sie"; buttons and menu items in the infinitive ("Speichern", "Abbrechen"); German quotes
„…“.

| English | Deutsch |
|---|---|
| embroidery / machine embroidery | Stickerei / Maschinenstickerei |
| design (the embroidery document) | Design (das Design) |
| stitch / stitches | Stich / Stiche |
| needle drop (needle point) | Nadeleinstich |
| running stitch (run) | Steppstich |
| triple run (bean stitch) | dreifacher Steppstich |
| satin, satin column | Plattstich, Plattstichsäule |
| satin border / satin line | Plattstichrand / Plattstichlinie |
| fill (tatami) | Füllung (Tatami-Füllung) |
| contour fill | Konturfüllung |
| motif fill / motif run | Motivfüllung / Motivlinie |
| stipple | Mäanderfüllung |
| cross-stitch | Kreuzstich |
| open fill | offene Füllung |
| appliqué · placement line · tack-down · cover | Applikation · Positionierlinie · Heftstich · Abdeckung |
| underlay (centre run, edge run, zig-zag, double zig-zag) | Unterlage (Mittellinie, Randlinie, Zickzack, Doppel-Zickzack) |
| pull compensation / push compensation | Zugausgleich / Schubausgleich |
| density (stitch spacing / row spacing) | Dichte (Stichabstand / Reihenabstand) |
| stitch length | Stichlänge |
| short stitches | kurze Stiche |
| split satin | geteilter Plattstich |
| stagger | Versatz |
| lock stitch (tie-in / tie-off) | Vernähstich (Anfangs- / Endvernähung) |
| jump | Sprungstich |
| trim (thread cut) | Fadenschnitt |
| colour change / thread change | Farbwechsel |
| stop | Stopp |
| thread · thread chart · palette | Garn · Garnkarte · Garnpalette |
| hoop | Stickrahmen (Rahmen) |
| hooping (one hoop position of a large design) · multi-hooping | Einspannung · Mehrfacheinspannung |
| registration marks | Passermarken |
| fabric · stabiliser (backing) · knockdown stitch | Stoff · Stickvlies · Niederhaltestich |
| tear-away / cut-away · topping | Abreißvlies / Schneidvlies · Deckfolie |
| backstitch · stem stitch · blanket stitch · basting | Rückstich · Stielstich · Langettenstich · Heften |
| colourway · template | Farbvariante · Vorlage |
| lettering · font · monogram · kerning · baseline | Beschriftung · Schriftart · Monogramm · Unterschneidung · Grundlinie |
| digitize · auto-digitize · trace | digitalisieren · automatisch digitalisieren · nachzeichnen |
| object · shape · outline · hole | Objekt · Form · Umriss · Loch |
| point (node) · handle | Punkt · Anfasser |
| sewing order · travel run · entry / exit point | Stickreihenfolge · Verbindungsstich · Einstiegs- / Ausstiegspunkt |
| sew-out · simulator | Probestickerei · Sticksimulation |
| machine file · export · import | Maschinendatei · exportieren · importieren |
| tracing image (backdrop) · canvas | Vorlagenbild · Arbeitsfläche |
| density map | Dichtekarte |
| free-standing lace (FSL) | freistehende Spitze |
| frame (decorative) · element library | Zierrahmen · Elementbibliothek |
| envelope · mirror · wreath (radial copies) · array | Hülle · Spiegeln · Kranz · Raster |
| weld · subtract · intersect · divide | Vereinen · Subtrahieren · Schnittmenge · Teilen |
| linked copy · test swatch | verknüpfte Kopie · Testmuster |
| redwork · branching | Redwork · Verzweigung |

## Spanish (Español, `es`)

Neutral international Spanish, informal "tú" in instructions ("Selecciona primero un objeto");
buttons and menu items in the infinitive ("Guardar", "Cancelar"); quotes “…”.

| English | Español |
|---|---|
| embroidery / machine embroidery | bordado / bordado a máquina |
| design (the embroidery document) | diseño |
| stitch / stitches | puntada / puntadas |
| needle drop (needle point) | penetración de aguja |
| running stitch (run) | puntada recta |
| triple run (bean stitch) | puntada recta triple |
| satin, satin column | puntada satén, columna de satén |
| satin border / satin line | borde satén / línea satén |
| fill (tatami) | relleno (relleno tatami) |
| contour fill | relleno de contorno |
| motif fill / motif run | relleno de motivos / línea de motivos |
| stipple | relleno meandro |
| cross-stitch | punto de cruz |
| open fill | relleno abierto |
| appliqué · placement line · tack-down · cover | aplicación · línea de colocación · puntada de sujeción · cubierta |
| underlay (centre run, edge run, zig-zag, double zig-zag) | refuerzo / base (central, de borde, zigzag, doble zigzag) |
| pull compensation / push compensation | compensación de tirón / compensación de empuje |
| density (stitch spacing / row spacing) | densidad (espaciado de puntadas / de filas) |
| stitch length | largo de puntada |
| short stitches | puntadas cortas |
| split satin | satén dividido |
| stagger | escalonado |
| lock stitch (tie-in / tie-off) | puntada de remate (remate inicial / final) |
| jump | salto |
| trim (thread cut) | corte de hilo |
| colour change / thread change | cambio de color |
| stop | parada |
| thread · thread chart · palette | hilo · carta de hilos · paleta |
| hoop | bastidor |
| hooping (one hoop position of a large design) · multi-hooping | colocación (del bastidor) · varias colocaciones |
| registration marks | marcas de registro |
| fabric · stabiliser (backing) · knockdown stitch | tela · entretela (estabilizador) · puntada de aplanado |
| tear-away / cut-away · topping | rasgable / recortable · cubierta superior |
| backstitch · stem stitch · blanket stitch · basting | pespunte · punto de tallo · punto de festón · hilvanado |
| colourway · template | variante de color · plantilla |
| lettering · font · monogram · kerning · baseline | letras · fuente · monograma · interletraje · línea base |
| digitize · auto-digitize · trace | digitalizar · autodigitalizar · calcar |
| object · shape · outline · hole | objeto · forma · contorno · agujero |
| point (node) · handle | punto · manejador |
| sewing order · travel run · entry / exit point | orden de bordado · puntada de recorrido · punto de entrada / salida |
| sew-out · simulator | prueba de bordado · simulador de bordado |
| machine file · export · import | archivo de máquina · exportar · importar |
| tracing image (backdrop) · canvas | imagen de referencia · lienzo |
| density map | mapa de densidad |
| free-standing lace (FSL) | encaje independiente |
| frame (decorative) · element library | marco decorativo · biblioteca de elementos |
| envelope · mirror · wreath (radial copies) · array | envolvente · reflejar · corona · matriz |
| weld · subtract · intersect · divide | unir · restar · intersecar · dividir |
| linked copy · test swatch | copia vinculada · muestra de prueba |
| redwork · branching | redwork · ramificación |

## French (Français, `fr`)

"Vous"; buttons and menu items in the infinitive ("Enregistrer", "Annuler"); quotes « … ».
"Point" means a stitch, so a point of a path is a **nœud**.

| English | Français |
|---|---|
| embroidery / machine embroidery | broderie / broderie machine |
| design (the embroidery document) | dessin (de broderie) |
| stitch / stitches | point / points |
| needle drop (needle point) | pénétration de l’aiguille |
| running stitch (run) | point droit |
| triple run (bean stitch) | point droit triple |
| satin, satin column | satin (point bourdon), colonne satin |
| satin border / satin line | bordure satin / ligne satin |
| fill (tatami) | remplissage (remplissage tatami) |
| contour fill | remplissage contour |
| motif fill / motif run | remplissage à motifs / ligne de motifs |
| stipple | remplissage pointillé |
| cross-stitch | point de croix |
| open fill | remplissage ajouré |
| appliqué · placement line · tack-down · cover | appliqué · ligne de placement · point de fixation · recouvrement |
| underlay (centre run, edge run, zig-zag, double zig-zag) | sous-couche (ligne centrale, ligne de bord, zigzag, double zigzag) |
| pull compensation / push compensation | compensation de traction / compensation de poussée |
| density (stitch spacing / row spacing) | densité (espacement des points / des rangs) |
| stitch length | longueur de point |
| short stitches | points courts |
| split satin | satin fractionné |
| stagger | décalage |
| lock stitch (tie-in / tie-off) | point d’arrêt (arrêt de début / de fin) |
| jump | saut |
| trim (thread cut) | coupe de fil |
| colour change / thread change | changement de couleur |
| stop | arrêt |
| thread · thread chart · palette | fil · nuancier · palette |
| hoop | cadre (de broderie) |
| hooping (one hoop position of a large design) · multi-hooping | cadrage · multi-cadrage |
| registration marks | repères d’alignement |
| fabric · stabiliser (backing) · knockdown stitch | tissu · stabilisateur · point d’écrasement |
| tear-away / cut-away · topping | déchirable / à découper · film de surface |
| backstitch · stem stitch · blanket stitch · basting | point arrière · point de tige · point de feston · faufilage |
| colourway · template | variante de couleurs · modèle |
| lettering · font · monogram · kerning · baseline | lettrage · police · monogramme · crénage · ligne de base |
| digitize · auto-digitize · trace | digitaliser · digitalisation automatique · décalquer |
| object · shape · outline · hole | objet · forme · contour · trou |
| point (node) · handle | nœud · poignée |
| sewing order · travel run · entry / exit point | ordre de broderie · point de déplacement · point d’entrée / de sortie |
| sew-out · simulator | essai de broderie · simulateur de broderie |
| machine file · export · import | fichier machine · exporter · importer |
| tracing image (backdrop) · canvas | image de calque · plan de travail |
| density map | carte de densité |
| free-standing lace (FSL) | dentelle autoportante |
| frame (decorative) · element library | cadre décoratif · bibliothèque d’éléments |
| envelope · mirror · wreath (radial copies) · array | enveloppe · miroir · couronne · grille |
| weld · subtract · intersect · divide | unir · soustraire · intersection · diviser |
| linked copy · test swatch | copie liée · échantillon test |
| redwork · branching | redwork · embranchement |

## Not translated yet

These still speak English only in German, Spanish and French (they carry English and Turkish
texts of their own):

- engine messages: warnings show the translated summary or detail text (`warnings.codes` /
  `warnings.detail`) with the numbers read from the English message (`app/labels.ts`);
- PDF reports and contact sheets (`kasnak-report`; the request type allows `en` / `tr` only);
- names in bilingual data: element-library items and categories, monogram styles and thread
  names (`packages/elements`), product mock-up garments, placements and colours;
- the web personalisation mode (`apps/web/src/personalise/strings.ts`).
