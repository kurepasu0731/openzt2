use crate::source_document::{
    ordered_source_document_types::{OrderedSourceDocumentChild, OrderedSourceDocumentNode},
    ui::model::SourceUiWidgetKind,
};

pub fn corrected_cursor_filename(filename: &str) -> &str {
    // Mode XML names `rotateobj.cur`; the installed rotation cursor is `rotobj.cur`.
    if filename.eq_ignore_ascii_case("rotateobj.cur") {
        "rotobj.cur"
    } else {
        filename
    }
}

pub fn corrected_audio_clip_path(path: &str) -> Option<&'static str> {
    [
        (
            "entities/units/animals/shared/sound/generic_fo3otstep_dirt4.wav",
            "entities/units/animals/shared/sound/generic_footstep_dirt4.wav",
        ),
        (
            "entities/units/animals/ternarctic/sound/ternarctic_adult_f_call.wav",
            "entities/units/animals/ternarctic/sound/ternartic_adult_f_call.wav",
        ),
        ("sounds/b_bf_loop.wav", "sounds/b_bf_lop.wav"),
        (
            "entities/units/animals/thylacine/sound/thylacinel_adult_play_roar.wav",
            "entities/units/animals/thylacine/sound/thylacine_adult_play_roar.wav",
        ),
        (
            "entities/units/animals/thylacine/sound/thylacinel_young_play_roar.wav",
            "entities/units/animals/thylacine/sound/thylacine_young_play_roar.wav",
        ),
    ]
    .into_iter()
    .find_map(|(misspelled, corrected)| path.eq_ignore_ascii_case(misspelled).then_some(corrected))
}

/// Five award layouts use `<chlidren>` around ordinary UI widgets.
pub fn is_misspelled_children_wrapper(node: &OrderedSourceDocumentNode) -> bool {
    if node.name != "chlidren" || !node.attributes.is_empty() {
        return false;
    }
    let mut widget_count = 0;
    let structural_match = node.children.items().iter().all(|child| match child {
        OrderedSourceDocumentChild::Element(child) => {
            widget_count += 1;
            SourceUiWidgetKind::is_known_tag(&child.name)
        }
        OrderedSourceDocumentChild::Text(text) => text.value().trim().is_empty(),
        OrderedSourceDocumentChild::Comment => true,
        OrderedSourceDocumentChild::ProcessingInstruction => false,
    });
    structural_match && widget_count != 0
}


/// The original black rhinoceros sound document ships a malformed minimum
/// distance. Restrict the repair to the observed file, field and spelling.
pub fn corrected_audio_numeric_value(path: &str, field: &str, value: &str) -> Option<&'static str> {
    (path.eq_ignore_ascii_case("entities/sound/rhinocerosblack.xml")
        && field == "mindist"
        && value == "2ssss")
        .then_some("2")
}

#[cfg(test)]
mod classic_audio_tests {
    use super::*;

    #[test]
    fn correct_only_the_observed_rhinoceros_distance_typo() {
        let path = "entities/sound/rhinocerosblack.xml";
        assert_eq!(corrected_audio_numeric_value(path, "mindist", "2ssss"), Some("2"));
        assert_eq!(corrected_audio_numeric_value(path, "mindist", "3ssss"), None);
        assert_eq!(corrected_audio_numeric_value(path, "maxdist", "2ssss"), None);
        assert_eq!(corrected_audio_numeric_value("entities/sound/other.xml", "mindist", "2ssss"), None);
    }
}

/// Classic source definitions contain observed model filename mismatches.
/// Restrict these aliases to verified paths, not a generic fuzzy model lookup.
pub fn corrected_classic_model_path(path: &str) -> Option<&'static str> {
    let path = path.replace('\\', "/");
    [
        ("entities/objects/fences/bamboogate_st/bamboogate_st_post.nif",
         "entities/objects/fences/bamboogate_st/bamboo_st_post.nif"),
        ("entities/objects/fences/lowbamboogate_st/lowbamboogate_st_post.nif",
         "entities/objects/fences/lowbamboogate_st/lowbamboo_st_post.nif"),
        // The tall jungle gate has no dedicated post. Its matching tall
        // jungle fence has the same theme and broken-fence definition.
        ("entities/objects/fences/junglefencegate_jt/junglefencegate_jt_post.nif",
         "entities/objects/fences/junglefence_jt/junglefence_jt_post.nif"),
        // Staff and post-rail gates share the authored broken fence type,
        // and the post-rail gate references the staff gate's purchase icon.
        ("entities/objects/fences/staffgate_df/staffgate_df_post.nif",
         "entities/objects/fences/postrailgate_df/postrailgate_df_post.nif"),
        // The classic biome definition includes an A suffix absent from the archive.
        ("biomes/z_detail/tropicalrainforest/detailsmallrocka_rainforest.nif",
         "biomes/z_detail/tropicalrainforest/detailsmallrock_rainforest.nif"),
        // The particle XML spells the word correctly; its original NIF does not.
        ("world/particlesystems/emoticons/emote_exclamation.nif",
         "world/particlesystems/emoticons/emote_exclaimation.nif"),
    ].into_iter().find_map(|(authored, available)| path.eq_ignore_ascii_case(authored).then_some(available))
}

/// The original release references B variants of these two animal vocalizations
/// but only supplies A. Reuse the same animal, age and vocalization, never a
/// different sound category. The caller tries the exact asset first.
pub fn classic_missing_audio_variant(path: &str) -> Option<&'static str> {
    let path = path.replace('\\', "/");
    [
        ("entities/units/animals/giraffe/sound/giraffe_young_bleatb.wav",
         "entities/units/animals/giraffe/sound/giraffe_young_bleata.wav"),
        ("entities/units/animals/zebracommon/sound/zebracommon_young_contentmentsighb.wav",
         "entities/units/animals/zebracommon/sound/zebracommon_young_contentmentsigha.wav"),
    ].into_iter().find_map(|(authored, available)| path.eq_ignore_ascii_case(authored).then_some(available))
}

/// Classic texture aliases are limited to known assets. The original small
/// and large transport crate definitions reference absent scenery icons;
/// the base archives include a single shared crate icon.
pub fn corrected_classic_texture_path(path: &str) -> Option<&'static str> {
    let path = path.replace('\\', "/");
    [
        ("entities/objects/eggs/nilecrocodile_egg/nilecrocodile_egg.dds",
         "entities/objects/eggs/crocodilenile_egg/crocodilenile_egg.dds"),
        ("entities/objects/scenery/crate_small_df/crate_small_df_icon.tga",
         "ui/shared/crateicon.dds"),
        ("entities/objects/scenery/crate_large_df/crate_large_df_icon.tga",
         "ui/shared/crateicon.dds"),
        // The original info panel includes a dedicated recyclables icon.
        ("entities/objects/items/recyclableground/recyclableground_icon.tga",
         "ui/infopan/icon_recyclables.dds"),
    ].into_iter().find_map(|(authored, available)| path.eq_ignore_ascii_case(authored).then_some(available))
}

#[cfg(test)]
mod classic_model_alias_tests {
    use super::*;

    #[test]
    fn rainforest_detail_rock_uses_the_installed_filename() {
        assert_eq!(
            corrected_classic_model_path("Biomes\\z_detail\\tropicalrainforest\\DetailSmallRockA_Rainforest.nif"),
            Some("biomes/z_detail/tropicalrainforest/detailsmallrock_rainforest.nif"),
        );
        assert_eq!(corrected_classic_model_path("biomes/z_detail/tropicalrainforest/detailsmallrockb_rainforest.nif"), None);
    }

    #[test]
    fn staff_gate_fallback_is_limited_to_the_missing_post() {
        assert_eq!(
            corrected_classic_model_path("entities/objects/fences/staffgate_df/staffgate_df_post.nif"),
            Some("entities/objects/fences/postrailgate_df/postrailgate_df_post.nif"),
        );
        assert_eq!(corrected_classic_model_path("entities/objects/fences/staffgate_df/staffgate_df_anim.nif"), None);
    }

    #[test]
    fn exclamation_particle_uses_the_installed_misspelled_filename() {
        assert_eq!(
            corrected_classic_model_path("world/particlesystems/emoticons/emote_exclamation.nif"),
            Some("world/particlesystems/emoticons/emote_exclaimation.nif"),
        );
        assert_eq!(corrected_classic_model_path("world/particlesystems/emoticons/emote_question.nif"), None);
    }
}

#[cfg(test)]
mod classic_texture_alias_tests {
    use super::*;

    #[test]
    fn recyclable_ground_uses_the_original_recyclables_icon() {
        assert_eq!(
            corrected_classic_texture_path("entities\\objects\\items\\RecyclableGround\\RecyclableGround_icon.tga"),
            Some("ui/infopan/icon_recyclables.dds"),
        );
        assert_eq!(corrected_classic_texture_path("entities/objects/items/trashground/trashground_icon.tga"), None);
    }
}
