//! Bevy asset-path selection for original Blue Fang image sources.

pub fn select_bevy_image_asset_path_for_blue_fang_source_image(source_path: &str) -> String {
    let source_path = source_path.replace('\\', "/").to_ascii_lowercase();
    match source_path.rsplit_once('.') {
        Some((stem, extension @ ("cur" | "dds"))) => format!("{stem}.z2{extension}"),
        _ => source_path,
    }
}

#[cfg(test)]
mod classic_compatible_image_path_tests {
    use super::select_bevy_image_asset_path_for_blue_fang_source_image as select;

    #[test]
    fn native_and_authored_image_paths_share_the_compatibility_alias() {
        assert_eq!(select("Entities\\Objects\\Hedge.DDS"), "entities/objects/hedge.z2dds");
        assert_eq!(select("entities/objects/hedge.z2dds"), "entities/objects/hedge.z2dds");
        assert_eq!(select("entities/objects/sign.tga"), "entities/objects/sign.tga");
        assert_eq!(select("ui/cursor.cur"), "ui/cursor.z2cur");
    }
}
