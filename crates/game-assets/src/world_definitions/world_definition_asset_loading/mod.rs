use super::{
    world_definition_document_asset_and_demand_loaded_dependency_paths::WorldDefinitionAsset,
    world_definition_source_document_lowering::lower_resolved_world_definition_source_document_closure_to_canonical_document,
};
use crate::asset_source::AssetArchives;
use crate::source_document::{
    blue_fang_source_document_parsing::parse_blue_fang_source_document, path::AssetPath,
};
use bevy::{
    asset::{io::Reader, AssetLoader, LoadContext},
    prelude::*,
};
use std::{io, path::Path};

pub mod authored_binder_reference_resolution;
pub mod presentation_dependencies;
pub mod source_documents;
pub mod source_reference_discovery;

#[derive(TypePath)]
pub(super) struct WorldDefinitionAssetLoader {
    archives: AssetArchives,
    binder_source_paths: authored_binder_reference_resolution::AuthoredBinderSourcePathIndex,
}

impl FromWorld for WorldDefinitionAssetLoader {
    fn from_world(world: &mut World) -> Self {
        Self {
            archives: world.resource::<AssetArchives>().clone(),
            binder_source_paths: Default::default(),
        }
    }
}

impl AssetLoader for WorldDefinitionAssetLoader {
    type Asset = WorldDefinitionAsset;
    type Settings = ();
    type Error = io::Error;

    #[cfg_attr(feature = "tracing", tracing::instrument(name = "load_world_definition", skip_all))]
    async fn load(
        &self,
        reader: &mut dyn Reader,
        _: &(),
        context: &mut LoadContext<'_>,
    ) -> Result<Self::Asset, Self::Error> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).await?;
        let path = context.path().path().to_string_lossy().replace('\\', "/");
        let authored_type_registry_source_order = self
            .archives
            .first_enabled_archive_entry_order(Path::new(&path))
            .unwrap_or([u64::MAX; 2]);
        let primary = parse_blue_fang_source_document(AssetPath::new(&path), &bytes)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        let (documents, binder_source_index_revision) =
            source_documents::load_world_definition_source_documents(
                &self.archives,
                &self.binder_source_paths,
                context,
                &path,
                primary,
            )
            .await?;
        let (actor_manifest_resolution_index, resolved_models) =
            presentation_dependencies::resolve_world_definition_presentation_models(
                &self.archives,
                context,
                &path,
                &documents,
            )
            .await?;
        let mut document =
            lower_resolved_world_definition_source_document_closure_to_canonical_document(
                &documents,
                &actor_manifest_resolution_index,
                &path,
                authored_type_registry_source_order,
            )?
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("unsupported world-definition source {path}"),
                )
            })?;
        if self.archives.is_classic_edition() {
            if path.eq_ignore_ascii_case("world/worldlights.xml") {
                resolve_classic_world_light_samples(&self.archives, context, &mut document).await;
            } else if path.to_ascii_lowercase().starts_with("world/environments/") {
                for environment in &mut document.environments {
                    if environment.light_program.is_none()
                        && environment.light_samples.is_empty()
                        && environment.light_keyframes.is_empty()
                    {
                        environment.light_program = Some(openzt2_game_data::AssetId::from_key("world"));
                    }
                }
            }
        }
        let mut asset =
            presentation_dependencies::register_world_definition_presentation_dependencies(
                &self.archives,
                &path,
                &documents,
                document,
                &actor_manifest_resolution_index,
                &resolved_models,
            )?;
        if binder_source_index_revision.is_some_and(|revision| revision != self.archives.revision())
        {
            return Err(io::Error::other(
                "archive revision changed while loading authored binder dependencies",
            ));
        }
        asset.authored_binder_source_index_revision = binder_source_index_revision;
        Ok(asset)
    }

    fn extensions(&self) -> &[&str] {
        &["xml", "dl", "maxml", "zt2", "trk", "old"]
    }
}

fn unresolved_reference(from: &str, kind: &str, reference: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::NotFound,
        format!("{from} references missing {kind} {reference}"),
    )
}


/// The 2004 XML references NIF light rigs at each authored time of day.
/// Resolve those rigs into the same daylight sample representation as UC.
async fn resolve_classic_world_light_samples(
    archives: &AssetArchives,
    context: &mut LoadContext<'_>,
    document: &mut openzt2_game_data::world_definitions::document::WorldDefinitionDocument,
) {
    use std::collections::BTreeMap;
    use openzt2_game_data::{
        AssetId,
        scene_prefab::{PrefabLightKind, ScenePrefabDocument},
        world_definitions::environment::{EnvironmentLightKind, EnvironmentLightTarget},
    };
    use crate::source_document::source_document_semantic_name::canonicalize_source_document_record_key;
    let (_, paths) = archives.resolved_paths();
    let light_paths = paths.iter()
        .filter(|path| path.starts_with("world/lights")
            && path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("nif")))
        .map(|path| {
            let source = path.to_string_lossy();
            (AssetId::from_key(&canonicalize_source_document_record_key(&source)), path.clone())
        })
        .collect::<BTreeMap<_, _>>();
    let mut scenes: BTreeMap<AssetId, Option<ScenePrefabDocument>> = BTreeMap::new();
    for environment in &mut document.environments {
        let mut directional = Vec::new();
        for sample in &mut environment.light_samples {
            if sample.model == AssetId::default()
                || !matches!(sample.target, EnvironmentLightTarget::Object | EnvironmentLightTarget::Terrain)
                || sample.kind != EnvironmentLightKind::Ambient
            {
                continue;
            }
            if !scenes.contains_key(&sample.model) {
                let scene = if let Some(path) = light_paths.get(&sample.model) {
                    let source = path.to_string_lossy().into_owned();
                    match context.read_asset_bytes(source.clone()).await {
                        Ok(bytes) => match crate::model_source::native_model_source_lowering::lower_legacy_light_scene(&source, &bytes) {
                            Ok(scene) => Some(scene),
                            Err(error) => {
                                warn!(%source, %error, "could not lower classic NIF light rig");
                                None
                            }
                        },
                        Err(error) => {
                            warn!(%source, %error, "could not read classic NIF light rig");
                            None
                        }
                    }
                } else {
                    warn!(model = ?sample.model, "classic light rig path not found");
                    None
                };
                scenes.insert(sample.model, scene);
            }
            let Some(Some(scene)) = scenes.get(&sample.model) else {
                continue;
            };
            let mut ambient = Vec3::ZERO;
            let mut rank = 0usize;
            for entity in &scene.entities {
                for light in &entity.lights {
                    match light.kind {
                        PrefabLightKind::Ambient => {
                            ambient += Vec3::from_array(light.color_srgb) * light.intensity;
                        }
                        PrefabLightKind::Directional => {
                            let Some(kind) = [EnvironmentLightKind::Sun, EnvironmentLightKind::Side, EnvironmentLightKind::Back].get(rank).copied() else {
                                continue;
                            };
                            let mut rotation = Quat::from_array(entity.transform.rotation_xyzw);
                            let mut parent = entity.parent;
                            // Prefab parents precede their children.
                            for _ in 0..scene.entities.len() {
                                let Some(ancestor) = scene.entities.get(parent as usize) else { break; };
                                rotation = Quat::from_array(ancestor.transform.rotation_xyzw) * rotation;
                                parent = ancestor.parent;
                            }
                            directional.push(openzt2_game_data::world_definitions::environment::EnvironmentLightSample {
                                kind,
                                child_index: rank as u16,
                                model: AssetId::default(),
                                ambient: [0.0; 3],
                                diffuse: light.color_srgb,
                                // The prefab representation does not carry separate NIF specular values.
                                specular: [0.0; 3],
                                direction: (rotation * Vec3::NEG_Z).to_array(),
                                intensity: light.intensity,
                                shadow: 0.0,
                                ..*sample
                            });
                            rank += 1;
                        }
                        PrefabLightKind::Point => {}
                    }
                }
            }
            sample.ambient = ambient.to_array();
        }
        environment.light_samples.extend(directional);
    }
}
