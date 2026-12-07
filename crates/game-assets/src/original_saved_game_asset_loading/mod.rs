//! Typed access to one original saved world and its own terrain dependency.

use crate::{
    asset_source::AssetArchives,
    source_document::{
        blue_fang_source_document_parsing::parse_blue_fang_source_document,
        ordered_source_document_types::{
            OrderedSourceDocument, OrderedSourceDocumentChild, OrderedSourceDocumentChildren,
            OrderedSourceDocumentNode,
        },
        path::AssetPath,
    },
    terrain::terrain_asset_types_and_borrowing_queries::TerrainAsset,
    world_scenario::{
        original_saved_world_configuration_loading::load_saved_world_configuration,
        saved_world_map_metadata::lower_saved_world_map_metadata,
        world_scenario_document_source::WorldScenarioDocumentSource,
        world_source_document_dependency_lowering::lower_saved_world_starting_document_with_scene_dependencies,
    },
};
use bevy::{
    asset::{io::Reader, AssetLoader, LoadContext},
    prelude::*,
};
use std::io;

#[derive(Asset, TypePath, Debug)]
pub struct OriginalSavedGameAsset {
    pub document: OrderedSourceDocument,
    pub source: WorldScenarioDocumentSource,
    pub terrain: Handle<TerrainAsset>,
    pub unlimited_cash: bool,
}

#[derive(TypePath)]
pub(crate) struct OriginalSavedGameAssetLoader {
    archives: AssetArchives,
}

impl FromWorld for OriginalSavedGameAssetLoader {
    fn from_world(world: &mut World) -> Self {
        Self {
            archives: world.resource::<AssetArchives>().clone(),
        }
    }
}

impl AssetLoader for OriginalSavedGameAssetLoader {
    type Asset = OriginalSavedGameAsset;
    type Settings = ();
    type Error = io::Error;

    async fn load(
        &self,
        reader: &mut dyn Reader,
        _: &(),
        context: &mut LoadContext<'_>,
    ) -> io::Result<Self::Asset> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).await?;
        let mut document = parse_blue_fang_source_document(
            AssetPath::new(&context.path().path().to_string_lossy()),
            &bytes,
        )
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        normalize_saved_context_root(&mut document)?;
        let path = context
            .path()
            .clone()
            .resolve_embed_str("terrain.dat")
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;
        let source_asset_id =
            openzt2_game_data::AssetId::from_virtual_path(&context.path().to_string());
        let mut source =
            lower_saved_world_map_metadata(&document, source_asset_id, &path.to_string(), None)?;
        let starting = lower_saved_world_starting_document_with_scene_dependencies(
            &document,
            &self.archives,
            context,
        )
        .await?;
        let mut starting_zoos = starting.document.starting_zoos;
        if starting_zoos.len() != 1 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "saved world must contain one starting world",
            ));
        }
        let map = source.document.maps.first().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "saved world has no map metadata",
            )
        })?;
        let manager = document
            .root
            .element_children()
            .find(|node| node.name == "BFContext")
            .and_then(|context| {
                context
                    .element_children()
                    .find(|node| node.name == "BFGManager")
            })
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidData, "saved world has no BFGManager")
            })?;
        let next = manager
            .attribute("topLevelGlobalID")
            .and_then(|value| value.parse::<u64>().ok())
            .filter(|next| *next != 0)
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    "saved BFGManager topLevelGlobalID is not a nonzero u64",
                )
            })?;
        starting_zoos[0].next_persistent_identifier = Some(next);
        starting_zoos[0].id = map.starting_zoo;
        starting_zoos[0].map = map.id;
        source.document.starting_zoos = starting_zoos;
        source.scenes = starting.scenes;
        let (configuration, unlimited_cash) =
            load_saved_world_configuration(&document, map.id, &self.archives, context).await?;
        source.document.scenarios = configuration.scenarios;
        source.document.scenario_script_bindings = configuration.scenario_script_bindings;
        let terrain = context.load(path);
        Ok(OriginalSavedGameAsset {
            document,
            source,
            terrain,
            unlimited_cash,
        })
    }

    fn extensions(&self) -> &[&str] {
        &["zt2"]
    }
}

pub struct OriginalSavedGameAssetPlugin;

impl Plugin for OriginalSavedGameAssetPlugin {
    fn build(&self, app: &mut App) {
        app.init_asset::<OriginalSavedGameAsset>()
            .init_asset_loader::<OriginalSavedGameAssetLoader>();
    }
}


/// Keep the existing downstream saved-world conversion contract while accepting
/// the direct BFContext form already supported by the map lowerer. The original
/// bytes, file path and all context attributes/children remain unchanged.
fn normalize_saved_context_root(document: &mut OrderedSourceDocument) -> io::Result<()> {
    if document.root.name.as_str() == "BFContext" {
        let span = document.root.span;
        let wrapper = OrderedSourceDocumentNode::new_synthetic_ordered_source_document_node(
            "saveRoot".into(), Vec::new(), OrderedSourceDocumentChildren::default(), span,
        );
        let context = std::mem::replace(&mut document.root, wrapper);
        document.root.children = OrderedSourceDocumentChildren::from_ordered_source_document_child_items(
            vec![OrderedSourceDocumentChild::Element(Box::new(context))],
        );
    }
    if document.root.name.as_str() != "saveRoot"
        || document.root.element_children().filter(|node| node.name.as_str() == "BFContext").count() != 1
    {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "saved zoo must contain one BFContext"));
    }
    Ok(())
}

#[cfg(test)]
mod saved_context_normalization_tests {
    use super::*;

    #[test]
    fn direct_context_is_wrapped_without_changing_source_data() {
        let mut document = parse_blue_fang_source_document(
            AssetPath::new("saved/world.zt2"),
            br#"<BFContext templateFile="config/freeform_mode.xml"><ZTStatus zooName="Test"/><BFGManager topLevelGlobalID="9"/></BFContext>"#,
        ).unwrap();
        let original = document.clone();
        normalize_saved_context_root(&mut document).unwrap();
        assert_eq!(document.path, original.path);
        assert_eq!(document.format, original.format);
        assert_eq!(document.root.name.as_str(), "saveRoot");
        assert_eq!(document.root.element_children().next(), Some(&original.root));
        let normalized = document.clone();
        normalize_saved_context_root(&mut document).unwrap();
        assert_eq!(document, normalized);
    }

    #[test]
    fn missing_or_duplicate_contexts_remain_invalid() {
        for xml in ["<saveRoot/>", "<other/>", "<saveRoot><BFContext/><BFContext/></saveRoot>"] {
            let mut document = parse_blue_fang_source_document(
                AssetPath::new("saved/world.zt2"), xml.as_bytes(),
            ).unwrap();
            assert!(normalize_saved_context_root(&mut document).is_err(), "{xml}");
        }
    }
}
