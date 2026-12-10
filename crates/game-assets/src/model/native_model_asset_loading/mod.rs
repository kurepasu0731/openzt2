//! Loads NIF, BFB and mod-supplied glTF models as glTF assets and labelled
//! subassets.

use std::io;

use bevy::{
    asset::{io::Reader, AssetApp, AssetLoader, LoadContext},
    gltf::{Gltf, GltfLoader, GltfLoaderSettings},
    prelude::*,
};

use crate::{
    asset_source::AssetArchives,
    {
        effect::ParticleEffectDocumentAsset,
        material::evaluated_effect_material_asset_construction::create_material_asset_from_evaluated_d3d9_effect,
        model::bevy_gltf_loader_configuration::create_bevy_gltf_loader_for_lowered_source_assets,
        model_source::{
            gltf_model_source::{
                gltf_model_scene_prefab, is_gltf_model_asset_path,
                replace_scene_prefab_renderables_with_whole_gltf_scene,
            },
            native_model_source_lowering::lower_native_model_source,
            native_model_source_lowering_types::LoweredNativeModel,
        },
        scene_prefab,
    },
};

const SCENE_LABEL: &str = "Scene";

#[derive(TypePath)]
struct NativeModelAssetLoader {
    bevy_gltf_loader: GltfLoader,
    archives: AssetArchives,
}

impl FromWorld for NativeModelAssetLoader {
    fn from_world(world: &mut World) -> Self {
        Self {
            bevy_gltf_loader: create_bevy_gltf_loader_for_lowered_source_assets(world),
            archives: world.resource::<AssetArchives>().clone(),
        }
    }
}

impl AssetLoader for NativeModelAssetLoader {
    type Asset = Gltf;
    type Settings = ();
    type Error = io::Error;

    #[cfg_attr(
        feature = "tracing",
        tracing::instrument(name = "load_native_model", skip_all)
    )]
    async fn load(
        &self,
        native_model_source_reader: &mut dyn Reader,
        _: &Self::Settings,
        native_model_load_context: &mut LoadContext<'_>,
    ) -> Result<Self::Asset, Self::Error> {
        let mut native_model_source_bytes = Vec::new();
        native_model_source_reader
            .read_to_end(&mut native_model_source_bytes)
            .await?;
        let native_model_asset_path = native_model_load_context
            .path()
            .path()
            .to_string_lossy()
            .into_owned();
        let mut lowered_native_model =
            if is_gltf_model_asset_path(native_model_load_context.path().path()) {
                if let Some(replacement) = self
                    .archives
                    .live_model_replacement(native_model_load_context.path().path())
                {
                    native_model_source_bytes = replacement.to_vec();
                }
                LoweredNativeModel {
                    scene_prefab_document: gltf_model_scene_prefab(
                        &native_model_asset_path,
                        &native_model_source_bytes,
                    )
                    .map_err(io::Error::other)?,
                    glb: native_model_source_bytes,
                    particle_effects: Vec::new(),
                    materials: Vec::new(),
                }
            } else {
                let replacement = self
                    .archives
                    .gltf_model_replacement(native_model_load_context.path().path())?;
                let lowered = lower_native_model_source(
                    &native_model_asset_path,
                    &native_model_source_bytes,
                    |texture_reference| {
                        self.archives
                            .resolve_model_texture_reference(
                                native_model_load_context.path().path(),
                                texture_reference,
                            )
                            .map(|resolved| resolved.to_string_lossy().into_owned())
                    },
                );
                match (lowered, replacement) {
                    (Ok(lowered), None) => lowered,
                    (Ok(lowered), Some(replacement)) => LoweredNativeModel {
                        scene_prefab_document:
                            replace_scene_prefab_renderables_with_whole_gltf_scene(
                                lowered.scene_prefab_document,
                                &native_model_asset_path,
                            ),
                        glb: replacement.to_vec(),
                        particle_effects: lowered.particle_effects,
                        materials: Vec::new(),
                    },
                    // A replacement still loads when the model it replaces cannot.
                    (Err(_), Some(replacement)) => LoweredNativeModel {
                        scene_prefab_document: gltf_model_scene_prefab(
                            &native_model_asset_path,
                            &replacement,
                        )
                        .map_err(io::Error::other)?,
                        glb: replacement.to_vec(),
                        particle_effects: Vec::new(),
                        materials: Vec::new(),
                    },
                    (Err(error), None) => return Err(io::Error::other(error)),
                }
            };
        apply_classic_foliage_lod_switches(
            &self.archives,
            &native_model_asset_path,
            &mut lowered_native_model.scene_prefab_document,
        );
        let loaded_gltf = GltfLoader::load_gltf(
            &self.bevy_gltf_loader,
            &lowered_native_model.glb,
            native_model_load_context,
            &GltfLoaderSettings::default(),
        )
        .await
        .map_err(io::Error::other)?;

        for lowered_material in lowered_native_model.materials {
            let label = labelled_native_model_subasset_label(&lowered_material.labelled_asset_path)
                .ok_or_else(|| {
                    io::Error::new(io::ErrorKind::InvalidData, "invalid NIF material path")
                })?;
            let evaluated_pass_label_prefix = format!("{label}/effect-pass");
            let mut material = create_material_asset_from_evaluated_d3d9_effect(
                lowered_material.evaluated_d3d9_effect,
                lowered_material.texture_asset_paths,
                &evaluated_pass_label_prefix,
                native_model_load_context,
                &lowered_material.texture_coordinate_animations,
                &lowered_material.reflection_projections,
            )?;
            material.netimmerse_texture_binding = Some(lowered_material.texture_binding);
            native_model_load_context.add_labeled_asset(label, material);
        }

        native_model_load_context.labeled_asset_scope(SCENE_LABEL, |label_context| {
            Ok::<_, io::Error>(
                scene_prefab::create_scene_prefab_asset_and_load_dependencies(
                    lowered_native_model.scene_prefab_document,
                    label_context,
                ),
            )
        })?;

        for lowered_particle_effect in lowered_native_model.particle_effects {
            let label =
                labelled_native_model_subasset_label(&lowered_particle_effect.labelled_asset_path)
                    .ok_or_else(|| {
                        io::Error::new(io::ErrorKind::InvalidData, "invalid NIF effect path")
                    })?;
            native_model_load_context.labeled_asset_scope(label, |context| {
                if let openzt2_game_data::particle::ParticleEffectDocument::LegacyNif(effect) =
                    &lowered_particle_effect.particle_effect_document
                {
                    if let Some(texture) = &effect.base_texture {
                        let _: Handle<Image> = context.load(texture.clone());
                    }
                }
                Ok::<_, io::Error>(ParticleEffectDocumentAsset {
                    particle_document: lowered_particle_effect.particle_effect_document,
                })
            })?;
        }
        Ok(loaded_gltf)
    }

    fn extensions(&self) -> &[&str] {
        NATIVE_MODEL_EXTENSIONS
    }
}

/// Bevy matches loader extensions case-sensitively, and the shipped archives
/// keep some models as `.NIF` (Lion, Jaguar, LeopardSnow, PenguinEmperor).
/// glTF models from mods arrive under their routed extensions.
const NATIVE_MODEL_EXTENSIONS: &[&str] = &["nif", "bfb", "NIF", "BFB", "z2glb", "z2gltf"];

fn labelled_native_model_subasset_label(path: &str) -> Option<String> {
    path.split_once('#').map(|(_, label)| label.to_owned())
}

pub struct NativeModelAssetPlugin;

impl Plugin for NativeModelAssetPlugin {
    fn build(&self, application: &mut App) {
        application.preregister_asset_loader::<NativeModelAssetLoader>(NATIVE_MODEL_EXTENSIONS);
    }

    fn finish(&self, application: &mut App) {
        let native_model_asset_loader = NativeModelAssetLoader::from_world(application.world_mut());
        application.register_asset_loader(native_model_asset_loader);
    }
}


// The classic foliage binder can author nominal switch distances separately
// from the embedded NiLODNode. Only replace a complete, unambiguous group;
// preserve NIF defaults for missing, mismatched, or malformed definitions.
fn apply_classic_foliage_lod_switches(
    archives: &AssetArchives,
    model: &str,
    scene: &mut openzt2_game_data::scene_prefab::ScenePrefabDocument,
) {
    use crate::source_document::{
        blue_fang_source_document_parsing::parse_blue_fang_source_document,
        path::AssetPath,
    };
    use std::path::Path;
    if !archives.is_classic_edition() {
        return;
    }
    let model_key = AssetPath::new(model).key();
    if !model_key.starts_with("entities/objects/foliage/") || !model_key.ends_with(".nif") {
        return;
    }
    let Some(stem) = Path::new(&model_key).file_stem().and_then(|stem| stem.to_str()) else {
        return;
    };
    let binder = format!("entities/objects/foliage/ai/{stem}.xml");
    let Ok(bytes) = archives.read_source(Path::new(&binder)) else {
        return;
    };
    let Ok(document) = parse_blue_fang_source_document(AssetPath::new(&binder), &bytes) else {
        return;
    };
    let mut switches = Vec::new();
    collect_foliage_switches(&document.root, &model_key, &mut switches);
    let [thresholds] = switches.as_slice() else {
        return;
    };
    let mut lods = scene.entities.iter_mut().flat_map(|entity| entity.lods.iter_mut()).collect::<Vec<_>>();
    if apply_nominal_foliage_switches(&mut lods, thresholds) {
        bevy::log::debug!(model = %model, ?thresholds, "applied authored classic foliage LOD switch distances");
    }
}

fn collect_foliage_switches(
    node: &crate::source_document::ordered_source_document_types::OrderedSourceDocumentNode,
    model: &str,
    output: &mut Vec<Vec<f32>>,
) {
    use crate::source_document::path::AssetPath;
    if node.name.eq_ignore_ascii_case("BFSimpleLODComponent")
        && node.attribute("modelfile").is_some_and(|path| AssetPath::new(path).key() == model)
    {
        if let Some(value) = node.attribute("switch") {
            if let Ok(thresholds) = value.split_whitespace().map(str::parse::<f32>).collect::<Result<Vec<_>, _>>() {
                output.push(thresholds);
            }
        }
    }
    for child in node.element_children() {
        collect_foliage_switches(child, model, output);
    }
}

fn apply_nominal_foliage_switches(
    lods: &mut [&mut openzt2_game_data::scene_prefab::PrefabLod],
    thresholds: &[f32],
) -> bool {
    if lods.len() < 2 || lods.len() != thresholds.len() || thresholds.first() != Some(&0.0)
        || thresholds.iter().any(|value| !value.is_finite() || *value < 0.0)
        || thresholds.windows(2).any(|pair| pair[0] >= pair[1])
    {
        return false;
    }
    lods.sort_by_key(|lod| lod.ordinal);
    let group = lods[0].group_entity;
    if lods.iter().enumerate().any(|(index, lod)| {
        lod.group_entity != group || usize::from(lod.ordinal) != index || lod.active_without_range
    }) {
        return false;
    }
    let last_far = lods.last().unwrap().far_m;
    if last_far <= *thresholds.last().unwrap() || !last_far.is_finite() {
        return false;
    }
    for (index, lod) in lods.iter_mut().enumerate() {
        lod.near_m = thresholds[index];
        lod.far_m = thresholds.get(index + 1).copied().unwrap_or(last_far);
    }
    true
}

#[cfg(test)]
mod classic_foliage_lod_switch_tests {
    use super::*;
    use openzt2_game_data::scene_prefab::PrefabLod;

    #[test]
    fn matching_nominal_switches_extend_detail_and_keep_final_distance() {
        let mut lods = [(0.0, 5.0), (5.0, 10.0), (10.0, 13.0), (13.0, 999999.0)]
            .into_iter().enumerate().map(|(index, (near_m, far_m))| PrefabLod {
                group_entity: 1, ordinal: index as u16, center_m: [0.0; 3],
                near_m, far_m, active_without_range: false,
            }).collect::<Vec<_>>();
        let original = lods.clone();
        for invalid in [&[0.0, 12.0][..], &[0.0, 12.0, 12.0, 60.0], &[0.0, 12.0, f32::NAN, 60.0]] {
            assert!(!apply_nominal_foliage_switches(&mut lods.iter_mut().collect::<Vec<_>>(), invalid));
            assert_eq!(lods, original);
        }
        assert!(apply_nominal_foliage_switches(&mut lods.iter_mut().collect::<Vec<_>>(), &[0.0, 12.0, 24.0, 60.0]));
        assert_eq!(lods.iter().map(|lod| (lod.near_m, lod.far_m)).collect::<Vec<_>>(),
            vec![(0.0, 12.0), (12.0, 24.0), (24.0, 60.0), (60.0, 999999.0)]);
    }

    #[test]
    fn switch_collection_matches_only_the_declared_model() {
        use crate::source_document::{blue_fang_source_document_parsing::parse_blue_fang_source_document, path::AssetPath};
        let document = parse_blue_fang_source_document(
            AssetPath::new("entities/objects/foliage/ai/test.xml"),
            br#"<root><BFSimpleLODComponent modelfile="entities\objects\foliage\Test\test.nif" switch="0 12 24 60"/><BFSimpleLODComponent modelfile="other.nif" switch="0 1"/></root>"#,
        ).unwrap();
        let mut output = Vec::new();
        collect_foliage_switches(&document.root, "entities/objects/foliage/test/test.nif", &mut output);
        assert_eq!(output, vec![vec![0.0, 12.0, 24.0, 60.0]]);
    }
}
