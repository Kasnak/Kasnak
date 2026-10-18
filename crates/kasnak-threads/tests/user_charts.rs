//! User thread charts (CO-05, D-51): CSV and `.kasthreads` import, export and conversion
//! tables. All test data is invented (no brand chart data, D-18).

use kasnak_core::{Rgb, Thread};
use kasnak_threads::{
    ThreadChart, chart_by_id, conversion_table, find_chart, parse_chart_csv, parse_chart_file,
    parse_kasthreads, user_chart_id, write_kasthreads,
};

fn colors(c: &ThreadChart) -> Vec<Rgb> {
    c.threads.iter().map(|t| t.color).collect()
}

#[test]
fn csv_with_header_hex_and_brand() {
    let csv = "Name,Code,Hex,Brand\nSnow,1001,#FAFAFA,Example Poly\n\"Red, deep\",1002,a01020,Example Poly\nSky,1003,#7ac,Example Poly\n";
    let c = parse_chart_csv(csv.as_bytes(), "Example Poly 40").unwrap();
    assert_eq!(c.chart.id, "user-example-poly-40");
    assert_eq!(c.chart.name, "Example Poly 40");
    assert_eq!(c.brand.as_deref(), Some("Example Poly"));
    assert_eq!(c.chart.threads.len(), 3);
    assert_eq!(c.chart.threads[1].name, "Red, deep");
    assert_eq!(c.chart.threads[1].code.as_deref(), Some("1002"));
    assert_eq!(
        colors(&c.chart),
        vec![Rgb::new(250, 250, 250), Rgb::new(160, 16, 32), Rgb::new(0x77, 0xaa, 0xcc)]
    );
    assert!(c.skipped.is_empty());
}

#[test]
fn csv_semicolons_rgb_columns_bom_and_turkish_header() {
    let csv = "\u{feff}Kod;Renk Adı;R;G;B\r\n10;Kırmızı;200;10;20\r\n11;Gök Mavisi;90;160;220\r\n12;bozuk;300;0;0\r\n";
    let c = parse_chart_csv(csv.as_bytes(), "Stok").unwrap();
    assert_eq!(c.chart.threads.len(), 2);
    assert_eq!(c.chart.threads[0].name, "Kırmızı");
    assert_eq!(c.chart.threads[0].code.as_deref(), Some("10"));
    assert_eq!(c.chart.threads[1].color, Rgb::new(90, 160, 220));
    assert_eq!(c.skipped.len(), 1);
    assert!(c.skipped[0].starts_with("line 4"), "{:?}", c.skipped);
    assert_eq!(c.brand, None);
}

#[test]
fn csv_without_header_is_recognised_from_content() {
    // code, name, r, g, b — tab separated
    let csv = "2001\tLemon\t250\t230\t60\n2002\tForest\t30\t90\t50\n2003\tNight Sky\t20\t30\t70\n";
    let c = parse_chart_csv(csv.as_bytes(), "tabs").unwrap();
    assert_eq!(c.chart.threads.len(), 3);
    assert_eq!(c.chart.threads[0].name, "Lemon");
    assert_eq!(c.chart.threads[0].code.as_deref(), Some("2001"));
    assert_eq!(c.chart.threads[2].color, Rgb::new(20, 30, 70));
    // hex | name | code with pipes, and a constant brand column.
    let csv = "#112233|Ink|A-1|Brandless\n#445566|Slate|A-2|Brandless\n#778899|Mist|A-3|Brandless\n";
    let c = parse_chart_csv(csv.as_bytes(), "pipes").unwrap();
    assert_eq!(c.chart.threads[1].name, "Slate");
    assert_eq!(c.chart.threads[1].code.as_deref(), Some("A-2"));
    assert_eq!(c.brand.as_deref(), Some("Brandless"));
    // One rgb() cell per row.
    let csv = "name,rgb\nA,\"rgb(1, 2, 3)\"\nB,4 5 6\n";
    let c = parse_chart_csv(csv.as_bytes(), "x").unwrap();
    assert_eq!(colors(&c.chart), vec![Rgb::new(1, 2, 3), Rgb::new(4, 5, 6)]);
}

#[test]
fn csv_encodings_utf16_and_windows_1254() {
    let text = "name,hex\nŞeftali,#ffcc99\nIşık,#fff8e0\n";
    let mut utf16 = vec![0xFF, 0xFE];
    for u in text.encode_utf16() {
        utf16.extend_from_slice(&u.to_le_bytes());
    }
    let c = parse_chart_csv(&utf16, "u16").unwrap();
    assert_eq!(c.chart.threads[0].name, "Şeftali");
    // Windows-1254 bytes: Ş = 0xDE, ı = 0xFD, ş = 0xFE.
    let mut cp = b"name,hex\n".to_vec();
    cp.extend_from_slice(&[0xDE, b'e', b'f', b't', b'a', b'l', b'i']);
    cp.extend_from_slice(b",#ffcc99\nI");
    cp.extend_from_slice(&[0xFE, 0xFD, b'k']);
    cp.extend_from_slice(b",#fff8e0\n");
    let c = parse_chart_csv(&cp, "cp").unwrap();
    assert_eq!(c.chart.threads[0].name, "Şeftali");
    assert_eq!(c.chart.threads[1].name, "Işık");
}

#[test]
fn csv_errors_are_clear() {
    assert!(parse_chart_csv(b"", "x").is_err());
    let e = parse_chart_csv(b"name,code\nA,1\nB,2\n", "x").unwrap_err().to_string();
    assert!(e.contains("colour"), "{e}");
    assert!(parse_chart_csv(b"name,hex\nA,zzz\n", "x").is_err());
}

#[test]
fn csv_parser_never_panics_on_random_input() {
    let mut x: u64 = 0x1234_5678;
    let alphabet: &[u8] = b",;\t|\"#0123456789abcdefABCDEF \r\nxyz";
    for i in 0..2000 {
        let len = (i * 7) % 400;
        let bytes: Vec<u8> = (0..len)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                alphabet[(x % alphabet.len() as u64) as usize]
            })
            .collect();
        if let Ok(c) = parse_chart_csv(&bytes, "r") {
            assert!(!c.chart.threads.is_empty());
        }
        let _ = parse_chart_file("r.bin", &bytes);
        let _ = parse_kasthreads(&bytes);
    }
}

#[test]
fn kasthreads_round_trip_and_brand_handling() {
    let chart = ThreadChart {
        id: "user-my-stash".into(),
        name: "My stash".into(),
        threads: vec![
            Thread {
                color: Rgb::new(1, 2, 3),
                name: "Ink".into(),
                brand: Some("B1".into()),
                code: Some("7".into()),
            },
            Thread {
                color: Rgb::new(250, 240, 230),
                name: "Linen".into(),
                brand: Some("B1".into()),
                code: None,
            },
        ],
    };
    let json = write_kasthreads(&chart);
    assert!(json.contains("\"format\": \"kasnak-threads\""));
    assert!(json.contains("\"brand\": \"B1\""));
    let back = parse_kasthreads(json.as_bytes()).unwrap();
    assert_eq!(back.chart, chart);
    assert_eq!(back.brand.as_deref(), Some("B1"));
    // Mixed brands are stored per thread.
    let mut mixed = chart.clone();
    mixed.threads[1].brand = None;
    assert_eq!(parse_kasthreads(write_kasthreads(&mixed).as_bytes()).unwrap().chart, mixed);
    // A plain ThreadChart JSON (from the front end) is accepted, as is a newer version.
    let plain = r##"{"id":"x","name":"Plain","threads":[{"color":"#102030","name":"A"}]}"##;
    assert_eq!(parse_kasthreads(plain.as_bytes()).unwrap().chart.threads[0].color, Rgb::new(16, 32, 48));
    let newer = r##"{"format":"kasnak-threads","version":9,"name":"N","threads":[{"color":"#fff","name":"W","sparkle":true}]}"##;
    let n = parse_kasthreads(newer.as_bytes()).unwrap();
    assert_eq!(n.chart.id, "user-n");
    assert_eq!(n.skipped.len(), 1);
    // Wrong format / no threads / bad colour are errors.
    assert!(parse_kasthreads(br#"{"format":"other","threads":[]}"#).is_err());
    assert!(parse_kasthreads(br#"{"name":"E","threads":[]}"#).is_err());
    assert!(parse_kasthreads(br#"{"threads":[{"color":"red"}]}"#).is_err());
}

#[test]
fn chart_files_are_dispatched_by_name_and_content() {
    let csv = b"name,hex\nA,#010203\n";
    let c = parse_chart_file("C:\\charts\\Stash 2026.csv", csv).unwrap();
    assert_eq!(c.chart.name, "Stash 2026");
    assert_eq!(c.chart.id, "user-stash-2026");
    let json = br##"{"threads":[{"color":"#010203","name":"A"}]}"##;
    let j = parse_chart_file("mine.kasthreads", json).unwrap();
    assert_eq!(j.chart.name, "mine");
    assert_eq!(parse_chart_file("unknown.dat", json).unwrap().chart.threads.len(), 1);
    assert_eq!(parse_chart_file("unknown.dat", csv).unwrap().chart.threads.len(), 1);
}

#[test]
fn ids_and_lookup() {
    assert_eq!(user_chart_id("Benim İpliklerim"), "user-benim-ipliklerim");
    assert_eq!(user_chart_id("  ***  "), "user-chart");
    let user = ThreadChart { id: "user-a".into(), name: "A".into(), threads: vec![] };
    let clash = ThreadChart { id: "kasnak-basic".into(), name: "Mine".into(), threads: vec![] };
    assert_eq!(find_chart("user-a", std::slice::from_ref(&user)).unwrap().name, "A");
    // Built-in ids win on clashes (D-51).
    assert_eq!(find_chart("kasnak-basic", &[clash]).unwrap().name, "Kasnak basic");
    assert!(find_chart("nope", &[user]).is_none());
}

#[test]
fn conversion_table_maps_each_thread_to_its_nearest() {
    let pec = chart_by_id("brother-pec").unwrap();
    let jef = chart_by_id("janome-jef").unwrap();
    let t = conversion_table(&jef, &pec);
    assert_eq!(t.len(), jef.threads.len());
    for (i, row) in t.iter().enumerate() {
        assert_eq!(row.from_index, i);
        let j = row.to_index.unwrap();
        assert_eq!(row.to.as_ref().unwrap(), &pec.threads[j]);
        let d = row.delta_e.unwrap();
        // No other PEC entry is closer.
        for u in &pec.threads {
            assert!(kasnak_threads::ciede2000(row.from.color, u.color) >= d - 0.01);
        }
    }
    // JEF "Black" → PEC "Black" exactly.
    assert_eq!(t[0].to.as_ref().unwrap().name, "Black");
    assert_eq!(t[0].delta_e, Some(0.0));
    // Converting a chart to itself is the identity.
    for row in conversion_table(&pec, &pec) {
        assert_eq!(row.delta_e, Some(0.0));
        assert_eq!(row.to.unwrap().color, row.from.color);
    }
    // Empty target: no matches.
    let empty = ThreadChart { id: "e".into(), name: "e".into(), threads: vec![] };
    assert!(conversion_table(&pec, &empty).iter().all(|r| r.to.is_none() && r.delta_e.is_none()));
    // The JSON shape for the front ends.
    let v = serde_json::to_value(&t[0]).unwrap();
    assert_eq!(v["from_index"], 0);
    assert!(v["to"]["color"].is_string());
}
