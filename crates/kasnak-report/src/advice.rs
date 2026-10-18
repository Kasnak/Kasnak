//! Backing, topping and hooping advice (EF-19) from the fabric profile and the design density.

use crate::types::{Language, ReportStats};
use kasnak_core::{FabricProfile, UnderlayStrength};

/// Stabiliser advice for one fabric.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Advice {
    pub(crate) backing: String,
    pub(crate) topping: String,
    pub(crate) hooping: String,
    /// The user's own notes of a custom fabric.
    pub(crate) notes: Option<String>,
    /// Extra advice for dense designs.
    pub(crate) dense: Option<String>,
}

/// (backing, topping, hooping) in English and Turkish for the built-in fabrics.
type Texts = [(&'static str, &'static str); 3];

fn builtin(id: &str) -> Option<Texts> {
    let t = match id {
        "woven-cotton" => [
            ("Tear-away, 1 layer (2 for dense designs)", "Koparılabilir tela, 1 kat (yoğun tasarımda 2)"),
            ("Not needed", "Gerekmez"),
            ("Hoop firmly: smooth, not stretched", "Gergin ama esnetmeden kasnaklayın"),
        ],
        "denim" => [
            ("Tear-away or medium cut-away", "Koparılabilir veya orta kalınlıkta kesilebilir tela"),
            ("Not needed", "Gerekmez"),
            ("Sharp 90/14 needle on heavy denim", "Kalın kotta 90/14 sivri uçlu iğne"),
        ],
        "pique" => [
            ("Cut-away (no-show mesh on light colours)", "Kesilebilir tela (açık renklerde ince file tela)"),
            (
                "Water-soluble film on coarse piqué and small text",
                "Kaba pikede ve küçük yazıda suda eriyen film",
            ),
            ("Do not stretch the knit; ballpoint needle", "Örgüyü esnetmeyin; top uçlu iğne"),
        ],
        "knit" => [
            (
                "Cut-away; fusible no-show mesh on thin jersey",
                "Kesilebilir tela; ince süprede yapışkanlı file tela",
            ),
            (
                "Water-soluble film for small text (optional)",
                "Küçük yazılar için suda eriyen film (isteğe bağlı)",
            ),
            (
                "Do not stretch the fabric in the hoop; ballpoint needle",
                "Kumaşı kasnakta esnetmeyin; top uçlu iğne",
            ),
        ],
        "fleece" => [
            ("Cut-away", "Kesilebilir tela"),
            ("Water-soluble film", "Suda eriyen film"),
            (
                "Hoop gently or float to avoid hoop marks",
                "Kasnak izi kalmasın: hafif kasnaklayın veya yüzdürün",
            ),
        ],
        "towel" => [
            ("Tear-away or cut-away", "Koparılabilir veya kesilebilir tela"),
            ("Water-soluble film (essential)", "Suda eriyen film (şart)"),
            (
                "A knockdown stitch under the design flattens the pile",
                "Tasarım altındaki bastırma dikişi havları yatırır",
            ),
        ],
        "felt" => [
            ("Light tear-away or none", "Hafif koparılabilir tela veya hiç"),
            ("Not needed", "Gerekmez"),
            ("Felt can be hooped directly", "Keçe doğrudan kasnaklanabilir"),
        ],
        "leather" => [
            (
                "Tear-away or cut-away; float instead of hooping",
                "Koparılabilir veya kesilebilir tela; kasnaklamak yerine yüzdürün",
            ),
            ("Not needed", "Gerekmez"),
            (
                "Every needle hole is permanent: leather needle, test first",
                "Her iğne deliği kalıcıdır: deri iğnesi, önce deneyin",
            ),
        ],
        "cap" => [
            ("Stiff tear-away cap backing", "Sert koparılabilir şapka telası"),
            ("Not needed (water-soluble film on fleece caps)", "Gerekmez (polar şapkada suda eriyen film)"),
            (
                "Cap frame; sewn centre-out and bottom-up",
                "Şapka kasnağı; ortadan dışa ve alttan üste dikilir",
            ),
        ],
        _ => return None,
    };
    Some(t)
}

fn by_underlay(u: UnderlayStrength) -> Texts {
    match u {
        UnderlayStrength::Light => [
            ("Light tear-away", "Hafif koparılabilir tela"),
            ("As needed", "Gerektiğinde"),
            ("Hoop firmly without stretching", "Esnetmeden gergin kasnaklayın"),
        ],
        UnderlayStrength::Standard => [
            ("Tear-away (cut-away on stretchy fabric)", "Koparılabilir tela (esnek kumaşta kesilebilir)"),
            ("As needed", "Gerektiğinde"),
            ("Hoop firmly without stretching", "Esnetmeden gergin kasnaklayın"),
        ],
        UnderlayStrength::Strong => [
            ("Cut-away", "Kesilebilir tela"),
            ("Water-soluble film on textured fabric", "Dokulu kumaşta suda eriyen film"),
            ("Do not stretch the fabric in the hoop", "Kumaşı kasnakta esnetmeyin"),
        ],
    }
}

/// Stitches per cm² of the design's bounding box above which a second backing layer is advised
/// (a fully covered tatami area at 0.4 mm spacing has about 60–75).
const DENSE_PER_CM2: f64 = 60.0;
/// Stitch count above which a second backing layer is always advised.
const DENSE_STITCHES: usize = 40_000;

/// Advice for the design's fabric (`None` when no fabric is known).
pub(crate) fn advice(fabric: Option<&FabricProfile>, stats: &ReportStats, lang: Language) -> Option<Advice> {
    let fabric = fabric?;
    let pick = |p: (&'static str, &'static str)| match lang {
        Language::En => p.0.to_string(),
        Language::Tr => p.1.to_string(),
    };
    let (texts, notes) = match builtin(&fabric.id) {
        Some(t) => (t, None),
        None => {
            (by_underlay(fabric.underlay), Some(fabric.notes.trim().to_string()).filter(|n| !n.is_empty()))
        }
    };
    let area_cm2 = (stats.width_mm * stats.height_mm / 100.0).max(1.0);
    let dense = (stats.stitch_count as f64 / area_cm2 > DENSE_PER_CM2 || stats.stitch_count > DENSE_STITCHES)
        .then(|| {
            pick((
                "Dense design: add a second layer of backing",
                "Yoğun tasarım: ikinci kat alt tela ekleyin",
            ))
        });
    Some(Advice { backing: pick(texts[0]), topping: pick(texts[1]), hooping: pick(texts[2]), notes, dense })
}

#[cfg(test)]
mod tests {
    use super::*;
    use kasnak_core::defaults::builtin_fabrics;

    #[test]
    fn every_builtin_fabric_has_advice_in_both_languages() {
        let stats =
            ReportStats { width_mm: 100.0, height_mm: 100.0, stitch_count: 2_000, ..Default::default() };
        for f in builtin_fabrics() {
            assert!(builtin(&f.id).is_some(), "{}", f.id);
            let en = advice(Some(&f), &stats, Language::En).unwrap();
            let tr = advice(Some(&f), &stats, Language::Tr).unwrap();
            assert_ne!(en.backing, tr.backing);
            assert!(en.dense.is_none() && en.notes.is_none());
        }
        assert!(advice(None, &stats, Language::En).is_none());
    }

    #[test]
    fn custom_fabric_and_dense_designs() {
        let custom = FabricProfile {
            id: "my-silk".into(),
            name: "Silk".into(),
            spacing_factor: 1.0,
            pull_comp_add: 0.0,
            underlay: UnderlayStrength::Light,
            notes: "  Use a fine needle. ".into(),
            cap: false,
        };
        let dense =
            ReportStats { width_mm: 50.0, height_mm: 50.0, stitch_count: 20_000, ..Default::default() };
        let a = advice(Some(&custom), &dense, Language::En).unwrap();
        assert_eq!(a.backing, "Light tear-away");
        assert_eq!(a.notes.as_deref(), Some("Use a fine needle."));
        assert!(a.dense.is_some(), "80 stitches per cm²");
    }
}
