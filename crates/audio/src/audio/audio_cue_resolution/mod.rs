use openzt2_game_data::audio::{AudioUsage, AudioVariant, VARIANT_CUE_REFERENCE};

use openzt2_game_assets::audio::audio_asset_types::{AudioView, ResolvedAudioCue};

pub(super) fn resolve_weighted_audio_cue_variant<'a>(
    audio_asset_view: AudioView<'a>,
    cue: openzt2_game_data::AssetId,
    selection: u64,
    reference_depth: u8,
) -> Option<(ResolvedAudioCue<'a>, &'a AudioVariant, AudioUsage)> {
    if reference_depth == 8 {
        return None;
    }
    let resolved_cue = audio_asset_view.cue(cue)?;
    let unit_sample = (selection.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 40) as f32
        / (1_u64 << 24) as f32;
    let selected_index = weighted_variant_index(
        || resolved_cue.cue.variants.iter().map(|variant| variant.weight),
        unit_sample,
    )?;
    let selected_variant = &resolved_cue.cue.variants[selected_index];
    if selected_variant.flags & VARIANT_CUE_REFERENCE != 0 {
        resolve_weighted_audio_cue_variant(
            audio_asset_view,
            selected_variant.source_id,
            selection.rotate_left(13),
            reference_depth + 1,
        )
    } else {
        Some((resolved_cue, selected_variant, resolved_cue.cue.usage))
    }
}

fn weighted_variant_index<I: Iterator<Item = f32>>(
    weights: impl Fn() -> I,
    unit_sample: f32,
) -> Option<usize> {
    let valid = |weight: f32| weight.is_finite() && weight > 0.0;
    let total = weights().filter(|weight| valid(*weight)).sum::<f32>();
    if total <= 0.0 || !total.is_finite() || !(0.0..1.0).contains(&unit_sample) {
        return None;
    }
    let offset = unit_sample * total;
    let mut cumulative = 0.0;
    let mut last_positive = None;
    for (index, weight) in weights().enumerate() {
        if !valid(weight) {
            continue;
        }
        last_positive = Some(index);
        cumulative += weight;
        if offset < cumulative {
            return Some(index);
        }
    }
    // Rounding at the upper boundary must not select a disabled variant.
    last_positive
}

#[cfg(test)]
mod classic_audio_weight_tests {
    use super::*;

    #[test]
    fn zero_weight_variants_never_win_even_at_exact_boundaries() {
        let weights = [0.0, 1.0, 0.0, 1.0, 0.0];
        assert_eq!(weighted_variant_index(|| weights.into_iter(), 0.0), Some(1));
        assert_eq!(weighted_variant_index(|| weights.into_iter(), 0.5), Some(3));
        assert_eq!(weighted_variant_index(|| weights.into_iter(), 0.999_999_94), Some(3));
        assert_eq!(weighted_variant_index(|| [0.0, -1.0, f32::NAN].into_iter(), 0.0), None);
    }
}
