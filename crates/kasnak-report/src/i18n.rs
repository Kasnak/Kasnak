//! Labels (English / Turkish) and number, size, length and time formatting.

use crate::types::{Language, Units};

/// All label strings of the reports.
pub(crate) struct Labels {
    pub(crate) worksheet: &'static str,
    pub(crate) approval: &'static str,
    pub(crate) placement: &'static str,
    pub(crate) catalogue: &'static str,
    pub(crate) continued: &'static str,
    pub(crate) page_of: &'static str,
    pub(crate) generated: &'static str,
    pub(crate) customer: &'static str,
    pub(crate) colorway: &'static str,
    pub(crate) main_colorway: &'static str,
    pub(crate) size: &'static str,
    pub(crate) stitches: &'static str,
    pub(crate) stitches_short: &'static str,
    pub(crate) colours: &'static str,
    pub(crate) colour_blocks: &'static str,
    pub(crate) colour_changes: &'static str,
    pub(crate) trims: &'static str,
    pub(crate) stops: &'static str,
    pub(crate) time: &'static str,
    pub(crate) machine: &'static str,
    pub(crate) hoop: &'static str,
    pub(crate) fabric: &'static str,
    pub(crate) not_set: &'static str,
    pub(crate) needles_n: &'static str,
    pub(crate) single_needle: &'static str,
    pub(crate) backing: &'static str,
    pub(crate) topping: &'static str,
    pub(crate) hooping: &'static str,
    pub(crate) fabric_advice: &'static str,
    pub(crate) sequence: &'static str,
    pub(crate) col_no: &'static str,
    pub(crate) col_needle: &'static str,
    pub(crate) col_thread: &'static str,
    pub(crate) col_code: &'static str,
    pub(crate) col_stitches: &'static str,
    pub(crate) col_top: &'static str,
    pub(crate) col_bobbin: &'static str,
    pub(crate) col_after: &'static str,
    pub(crate) col_reason: &'static str,
    pub(crate) thread_usage: &'static str,
    pub(crate) total: &'static str,
    pub(crate) usage_note: &'static str,
    pub(crate) stops_title: &'static str,
    pub(crate) no_stops: &'static str,
    pub(crate) stop_change: &'static str,
    pub(crate) stop_cut_out: &'static str,
    pub(crate) stop_place: &'static str,
    pub(crate) stop_trim_fabric: &'static str,
    pub(crate) stop_pause: &'static str,
    pub(crate) stop_generic: &'static str,
    pub(crate) notes: &'static str,
    pub(crate) unknown_thread: &'static str,
    pub(crate) approve_title: &'static str,
    pub(crate) approve_text: &'static str,
    pub(crate) approved: &'static str,
    pub(crate) approved_changes: &'static str,
    pub(crate) not_approved: &'static str,
    pub(crate) name_field: &'static str,
    pub(crate) signature: &'static str,
    pub(crate) date: &'static str,
    pub(crate) on_product: &'static str,
    pub(crate) colour_versions: &'static str,
    pub(crate) thread_total: &'static str,
    pub(crate) colours_count: &'static str,
    pub(crate) colour_note: &'static str,
    pub(crate) print_100: &'static str,
    pub(crate) check_ruler: &'static str,
    pub(crate) hoop_centre: &'static str,
    pub(crate) design_centre: &'static str,
    pub(crate) hoop_outline: &'static str,
    pub(crate) tile: &'static str,
    pub(crate) tile_row_col: &'static str,
    pub(crate) overlap_hint: &'static str,
    pub(crate) top_marker: &'static str,
    pub(crate) grid: &'static str,
    pub(crate) designs: &'static str,
    pub(crate) unreadable: &'static str,
    pub(crate) hoopings_title: &'static str,
    pub(crate) hoopings_count: &'static str,
    pub(crate) hooping_n: &'static str,
    pub(crate) one_hooping: &'static str,
    pub(crate) hoopings_label: &'static str,
    pub(crate) flow_hoop: &'static str,
    pub(crate) flow_sew: &'static str,
    pub(crate) flow_rehoop: &'static str,
    pub(crate) flow_repeat: &'static str,
    pub(crate) step_hoop_first: &'static str,
    pub(crate) step_rehoop: &'static str,
    pub(crate) step_align: &'static str,
    pub(crate) step_sew: &'static str,
    pub(crate) step_sew_file: &'static str,
    pub(crate) step_marks_out: &'static str,
    pub(crate) dir_right: &'static str,
    pub(crate) dir_left: &'static str,
    pub(crate) dir_up: &'static str,
    pub(crate) dir_down: &'static str,
    pub(crate) rotated: &'static str,
    pub(crate) roster_title: &'static str,
    pub(crate) roster_rows: &'static str,
    pub(crate) col_done: &'static str,
    pub(crate) column_n: &'static str,
}

const EN: Labels = Labels {
    worksheet: "Production worksheet",
    approval: "Design approval",
    placement: "True-size placement print",
    catalogue: "Design catalogue",
    continued: "continued",
    page_of: "Page {n} of {m}",
    generated: "Made with Kasnak",
    customer: "Customer",
    colorway: "Colorway",
    main_colorway: "Main",
    size: "Size",
    stitches: "Stitches",
    stitches_short: "st.",
    colours: "Colours",
    colour_blocks: "{n} blocks, {m} threads",
    colour_changes: "Colour changes",
    trims: "Trims",
    stops: "Stops",
    time: "Sewing time (est.)",
    machine: "Machine",
    hoop: "Hoop",
    fabric: "Fabric",
    not_set: "not set",
    needles_n: "{n} needles",
    single_needle: "single needle",
    backing: "Backing",
    topping: "Topping",
    hooping: "Hooping",
    fabric_advice: "Fabric and stabiliser",
    sequence: "Colour sequence",
    col_no: "#",
    col_needle: "Needle",
    col_thread: "Thread",
    col_code: "Brand / code",
    col_stitches: "Stitches",
    col_top: "Top",
    col_bobbin: "Bobbin",
    col_after: "After stitch",
    col_reason: "What to do",
    thread_usage: "Thread usage per spool",
    total: "Total",
    usage_note: "Estimated lengths include the take-up of every stitch; plan 10–15 % extra.",
    stops_title: "Machine stops",
    no_stops: "No machine stops.",
    stop_change: "Change thread to {t}",
    stop_cut_out: "Take the appliqué fabric out of the hoop, cut along the cutting line, hoop the garment",
    stop_place: "Place the appliqué fabric over the placement line",
    stop_trim_fabric: "Trim the appliqué fabric close to the tack-down stitches",
    stop_pause: "Planned pause (stop connector): continue when ready",
    stop_generic: "Machine stop: check the design notes",
    notes: "Notes",
    unknown_thread: "Thread {n}",
    approve_title: "Approval",
    approve_text: "Please check the design, its size, colours and position, then sign and return this sheet.",
    approved: "Approved",
    approved_changes: "Approved with the changes noted",
    not_approved: "Not approved",
    name_field: "Name",
    signature: "Signature",
    date: "Date",
    on_product: "On the product",
    colour_versions: "Colour versions",
    thread_total: "Thread (top / bobbin)",
    colours_count: "{n} colours",
    colour_note: "Printed colours are approximate; thread colours are identified by their brand codes.",
    print_100: "Print at 100 % (actual size): turn off \"fit to page\" and any scaling.",
    check_ruler: "Before use, check that this ruler measures exactly {len}.",
    hoop_centre: "Hoop centre",
    design_centre: "Design centre",
    hoop_outline: "Hoop sewing field",
    tile: "Tile {t}",
    tile_row_col: "row {r} of {rs}, column {c} of {cs}",
    overlap_hint: "Overlap the shaded edges with the next sheet and line up the round marks.",
    top_marker: "TOP",
    grid: "Grid {g}",
    designs: "{n} designs",
    unreadable: "Could not read the file",
    hoopings_title: "Hooping order sheet",
    hoopings_count: "{n} hoopings",
    hooping_n: "Hooping {n}",
    one_hooping: "This design is sewn in one hooping.",
    hoopings_label: "Hoopings",
    flow_hoop: "Hoop",
    flow_sew: "Sew",
    flow_rehoop: "Re-hoop and align the marks",
    flow_repeat: "Repeat for every hooping",
    step_hoop_first: "Hoop the fabric with the hoop where the map shows hooping {n}.",
    step_rehoop: "Unhoop, then hoop the fabric again where the map shows hooping {n}.",
    step_align: "Line the hoop up with the registration marks sewn earlier (seen from the hoop centre): {marks}.",
    step_sew: "Sew this hooping: {n} stitches, {c} colours.",
    step_sew_file: "Sew the file {file}: {n} stitches, {c} colours.",
    step_marks_out: "It ends with {n} registration marks for the next hooping: leave them in the fabric.",
    dir_right: "right",
    dir_left: "left",
    dir_up: "up",
    dir_down: "down",
    rotated: "rotated {d}°",
    roster_title: "Team names",
    roster_rows: "{n} names",
    col_done: "Done",
    column_n: "Column {n}",
};

const TR: Labels = Labels {
    worksheet: "Üretim föyü",
    approval: "Tasarım onay formu",
    placement: "Gerçek boyutlu yerleşim şablonu",
    catalogue: "Tasarım kataloğu",
    continued: "devam",
    page_of: "Sayfa {n} / {m}",
    generated: "Kasnak ile hazırlandı",
    customer: "Müşteri",
    colorway: "Renk seçeneği",
    main_colorway: "Ana",
    size: "Boyut",
    stitches: "Dikiş sayısı",
    stitches_short: "dikiş",
    colours: "Renkler",
    colour_blocks: "{n} blok, {m} iplik",
    colour_changes: "Renk değişimi",
    trims: "İplik kesme",
    stops: "Duruşlar",
    time: "Dikim süresi (tahmini)",
    machine: "Makine",
    hoop: "Kasnak",
    fabric: "Kumaş",
    not_set: "seçilmedi",
    needles_n: "{n} iğne",
    single_needle: "tek iğne",
    backing: "Alt tela",
    topping: "Üst tela",
    hooping: "Kasnaklama",
    fabric_advice: "Kumaş ve tela",
    sequence: "Renk sırası",
    col_no: "#",
    col_needle: "İğne",
    col_thread: "İplik",
    col_code: "Marka / kod",
    col_stitches: "Dikiş",
    col_top: "Üst",
    col_bobbin: "Masura",
    col_after: "Dikişten sonra",
    col_reason: "Yapılacak iş",
    thread_usage: "Makara başına iplik tüketimi",
    total: "Toplam",
    usage_note: "Tahmini uzunluklar her dikişin iplik payını içerir; %10–15 fazla hesaplayın.",
    stops_title: "Makine duruşları",
    no_stops: "Makine duruşu yok.",
    stop_change: "İpliği değiştirin: {t}",
    stop_cut_out: "Aplike kumaşını kasnaktan çıkarın, kesim çizgisinden kesin, ürünü kasnaklayın",
    stop_place: "Aplike kumaşını yerleşim çizgisinin üzerine yerleştirin",
    stop_trim_fabric: "Aplike kumaşını tutturma dikişinin hemen dışından kesin",
    stop_pause: "Planlı duraklama (durma bağlantısı): hazır olunca devam edin",
    stop_generic: "Makine duruşu: tasarım notlarına bakın",
    notes: "Notlar",
    unknown_thread: "İplik {n}",
    approve_title: "Onay",
    approve_text: "Lütfen tasarımı, boyutunu, renklerini ve yerini kontrol edin; bu formu imzalayıp geri gönderin.",
    approved: "Onaylandı",
    approved_changes: "Belirtilen değişikliklerle onaylandı",
    not_approved: "Onaylanmadı",
    name_field: "Ad Soyad",
    signature: "İmza",
    date: "Tarih",
    on_product: "Ürün üzerinde",
    colour_versions: "Renk seçenekleri",
    thread_total: "İplik (üst / masura)",
    colours_count: "{n} renk",
    colour_note: "Basılı renkler yaklaşıktır; iplik renkleri marka kodlarıyla belirlenir.",
    print_100: "%100 (gerçek boyut) yazdırın: \"sayfaya sığdır\" ve tüm ölçeklemeyi kapatın.",
    check_ruler: "Kullanmadan önce bu cetvelin tam {len} ölçtüğünü kontrol edin.",
    hoop_centre: "Kasnak merkezi",
    design_centre: "Tasarım merkezi",
    hoop_outline: "Kasnak dikiş alanı",
    tile: "Parça {t}",
    tile_row_col: "satır {r} / {rs}, sütun {c} / {cs}",
    overlap_hint: "Gölgeli kenarları sonraki sayfayla üst üste getirin, yuvarlak işaretleri hizalayın.",
    top_marker: "ÜST",
    grid: "Izgara {g}",
    designs: "{n} tasarım",
    unreadable: "Dosya okunamadı",
    hoopings_title: "Kasnaklama sırası",
    hoopings_count: "{n} kasnaklama",
    hooping_n: "Kasnaklama {n}",
    one_hooping: "Bu tasarım tek kasnaklamada dikilir.",
    hoopings_label: "Kasnaklama",
    flow_hoop: "Kasnakla",
    flow_sew: "Dik",
    flow_rehoop: "Yeniden kasnakla, işaretleri hizala",
    flow_repeat: "Her kasnaklama için tekrarla",
    step_hoop_first: "Kumaşı, kasnak haritada {n}. kasnaklamanın gösterildiği yere gelecek şekilde kasnaklayın.",
    step_rehoop: "Kasnağı çıkarın; kumaşı haritada {n}. kasnaklamanın gösterildiği yere yeniden kasnaklayın.",
    step_align: "Kasnağı daha önce dikilen hizalama işaretleriyle hizalayın (kasnak merkezinden): {marks}.",
    step_sew: "Bu kasnaklamayı dikin: {n} dikiş, {c} renk.",
    step_sew_file: "{file} dosyasını dikin: {n} dikiş, {c} renk.",
    step_marks_out: "Sonraki kasnaklama için {n} hizalama işaretiyle biter: işaretleri kumaşta bırakın.",
    dir_right: "sağda",
    dir_left: "solda",
    dir_up: "yukarıda",
    dir_down: "aşağıda",
    rotated: "{d}° döndürülmüş",
    roster_title: "Takım isimleri",
    roster_rows: "{n} isim",
    col_done: "Tamam",
    column_n: "Sütun {n}",
};

/// Labels of a language.
pub(crate) fn labels(lang: Language) -> &'static Labels {
    match lang {
        Language::En => &EN,
        Language::Tr => &TR,
    }
}

/// Number formatting for a language and unit system.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Fmt {
    pub(crate) lang: Language,
    pub(crate) units: Units,
}

impl Fmt {
    pub(crate) fn new(lang: Language, units: Units) -> Fmt {
        Fmt { lang, units }
    }

    fn separators(&self) -> (char, char) {
        match self.lang {
            Language::En => ('.', ','),
            Language::Tr => (',', '.'),
        }
    }

    /// Integer with thousands separators.
    pub(crate) fn int(&self, n: u64) -> String {
        let digits = n.to_string();
        let sep = self.separators().1;
        let mut out = String::with_capacity(digits.len() + digits.len() / 3);
        for (i, ch) in digits.chars().enumerate() {
            if i > 0 && (digits.len() - i).is_multiple_of(3) {
                out.push(sep);
            }
            out.push(ch);
        }
        out
    }

    /// Decimal number with `decimals` places.
    pub(crate) fn dec(&self, v: f64, decimals: usize) -> String {
        let v = if v.is_finite() { v } else { 0.0 };
        let s = format!("{:.*}", decimals, v.abs());
        let (int_part, frac) = s.split_once('.').unwrap_or((&s, ""));
        let mut out = String::new();
        if v < 0.0 && s.chars().any(|c| c != '0' && c != '.') {
            out.push('-');
        }
        out.push_str(&self.int(int_part.parse().unwrap_or(0)));
        if !frac.is_empty() {
            out.push(self.separators().0);
            out.push_str(frac);
        }
        out
    }

    /// A length: `102.4 mm` or `4.03 in`.
    pub(crate) fn len(&self, mm: f64) -> String {
        match self.units {
            Units::Mm => format!("{} mm", self.dec(mm, 1)),
            Units::Inch => format!("{} in", self.dec(mm / 25.4, 2)),
        }
    }

    /// Width × height: `102.4 × 87.3 mm`.
    pub(crate) fn size(&self, w: f64, h: f64) -> String {
        match self.units {
            Units::Mm => format!("{} × {} mm", self.dec(w, 1), self.dec(h, 1)),
            Units::Inch => format!("{} × {} in", self.dec(w / 25.4, 2), self.dec(h / 25.4, 2)),
        }
    }

    /// Thread length: metres (mm units) or yards (inch units).
    pub(crate) fn thread(&self, m: f64) -> String {
        match self.units {
            Units::Mm => format!("{} m", self.dec(m, 1)),
            Units::Inch => format!("{} yd", self.dec(m / 0.9144, 1)),
        }
    }

    /// Duration: `1 h 05 min`, `12 min 30 s` / `1 sa 05 dk`, `12 dk 30 sn`.
    pub(crate) fn duration(&self, secs: f64) -> String {
        let total = if secs.is_finite() && secs > 0.0 { secs.round() as u64 } else { 0 };
        let (h, m, s) = (total / 3600, total / 60 % 60, total % 60);
        let (uh, um, us) = match self.lang {
            Language::En => ("h", "min", "s"),
            Language::Tr => ("sa", "dk", "sn"),
        };
        if h > 0 {
            format!("{h} {uh} {m:02} {um}")
        } else if m > 0 {
            format!("{m} {um} {s:02} {us}")
        } else {
            format!("{s} {us}")
        }
    }
}

/// Replace `{key}` placeholders.
pub(crate) fn fill(template: &str, pairs: &[(&str, &str)]) -> String {
    let mut s = template.to_string();
    for (k, v) in pairs {
        s = s.replace(&format!("{{{k}}}"), v);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_follow_the_language() {
        let en = Fmt::new(Language::En, Units::Mm);
        let tr = Fmt::new(Language::Tr, Units::Mm);
        assert_eq!(en.int(1_234_567), "1,234,567");
        assert_eq!(tr.int(1_234_567), "1.234.567");
        assert_eq!(en.int(12), "12");
        assert_eq!(en.dec(1234.56, 1), "1,234.6");
        assert_eq!(tr.dec(1234.56, 1), "1.234,6");
        assert_eq!(en.dec(-0.01, 1), "0.0");
        assert_eq!(en.dec(-2.5, 1), "-2.5");
        assert_eq!(en.size(102.44, 87.26), "102.4 × 87.3 mm");
        let inch = Fmt::new(Language::En, Units::Inch);
        assert_eq!(inch.size(101.6, 50.8), "4.00 × 2.00 in");
        assert_eq!(inch.thread(9.144), "10.0 yd");
        assert_eq!(en.duration(3900.0), "1 h 05 min");
        assert_eq!(tr.duration(750.0), "12 dk 30 sn");
        assert_eq!(en.duration(f64::NAN), "0 s");
        assert_eq!(fill("Page {n} of {m}", &[("n", "2"), ("m", "3")]), "Page 2 of 3");
    }
}
