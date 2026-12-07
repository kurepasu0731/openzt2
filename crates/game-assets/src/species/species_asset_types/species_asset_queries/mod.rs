use super::{SpeciesAsset, SpeciesAssets, SpeciesView, VariantHandle};
use bevy::prelude::*;
use openzt2_game_data::{
    species::{Species, SpeciesVariant, SpeciesVariantBinding},
    AssetId,
};

impl SpeciesAssets {
    /// Pending catalogue batches must finish before a missing saved species is an error.
    pub fn catalogue_load_is_pending(&self, server: &AssetServer) -> bool {
        self.revision.is_none()
            || self.dirty
            || !self.pending_paths.is_empty()
            || self.handles.iter().any(|handle| {
                !matches!(
                    server.load_state(handle.id()),
                    bevy::asset::LoadState::Loaded | bevy::asset::LoadState::Failed(_)
                )
            })
    }

    pub fn get<'a>(&'a self, assets: &'a Assets<SpeciesAsset>) -> Option<SpeciesView<'a>> {
        (!self.loaded_handles.is_empty()).then_some(SpeciesView {
            handles: &self.loaded_handles,
            by_species: &self.by_species,
            by_variant: &self.by_variant,
            assets,
        })
    }
}

impl<'a> SpeciesView<'a> {
    pub(super) fn documents(self) -> impl Iterator<Item = &'a SpeciesAsset> {
        self.handles
            .iter()
            .rev()
            .filter_map(|handle| self.assets.get(handle))
    }

    pub fn find(self, id: AssetId) -> Option<&'a Species> {
        self.assets
            .get(self.by_species.get(&id)?)?
            .document
            .species
            .iter()
            .find(|species| species.id == id)
    }

    pub fn species(self) -> impl Iterator<Item = &'a Species> {
        // Match find()'s precedence while preserving the existing reverse
        // document order. A patched species must not become two adoption
        // candidates merely because multiple documents contributed its ID.
        let mut seen = std::collections::BTreeSet::new();
        self.handles
            .iter()
            .rev()
            .filter_map(move |handle| self.assets.get(handle).map(|asset| (handle, asset)))
            .flat_map(|(handle, asset)| {
                asset.document.species.iter().map(move |species| (handle, species))
            })
            .filter_map(move |(handle, species)| {
                (self.by_species.get(&species.id) == Some(handle) && seen.insert(species.id))
                    .then_some(species)
            })
    }

    fn variant(self, declaration: &VariantHandle) -> Option<&'a SpeciesVariant> {
        self.assets
            .get(&declaration.document)?
            .document
            .variants
            .get(declaration.index)
            .map(|binding| &binding.variant)
    }

    pub fn variants(self, species: AssetId) -> impl Iterator<Item = &'a SpeciesVariant> {
        let has_concrete_adult = self.by_variant.values().any(|declaration| {
            declaration.species == species
                && self.variant(declaration).is_some_and(|variant| {
                    variant.life_stage == openzt2_game_data::species::LifeStage::Adult
                        && variant.sex != openzt2_game_data::species::Sex::Any
                })
        });
        self.by_variant
            .values()
            .filter(move |declaration| declaration.species == species)
            .filter_map(move |declaration| {
                let variant = self.variant(declaration)?;
                (!(has_concrete_adult
                    && variant.life_stage == openzt2_game_data::species::LifeStage::Adult
                    && variant.sex == openzt2_game_data::species::Sex::Any))
                    .then_some(variant)
            })
    }

    pub fn find_variant(self, id: AssetId) -> Option<&'a SpeciesVariant> {
        Some(&self.find_variant_binding(id)?.variant)
    }

    pub fn find_variant_binding(self, id: AssetId) -> Option<&'a SpeciesVariantBinding> {
        let declaration = self.by_variant.get(&id)?;
        let binding = self
            .assets
            .get(&declaration.document)?
            .document
            .variants
            .get(declaration.index)?;
        if binding.species != declaration.species || binding.variant.id != id {
            return None;
        }
        Some(binding)
    }

    pub fn find_variant_with_species(
        self,
        id: AssetId,
    ) -> Option<(&'a Species, &'a SpeciesVariant)> {
        let binding = self.find_variant_binding(id)?;
        Some((self.find(binding.species)?, &binding.variant))
    }

    /// Archive paths are case-insensitive: actor manifests and the resolved
    /// archive entry can spell the same model with different casing, so the
    /// paths compare by text rather than by their hashed identities.
    pub fn find_variant_by_model_path(self, model_path: &str) -> Option<&'a SpeciesVariant> {
        let model_path = model_path.replace('\\', "/");
        self.documents()
            .flat_map(|asset| &asset.document.variants)
            .map(|binding| &binding.variant)
            .find(|variant| {
                variant
                    .model
                    .replace('\\', "/")
                    .eq_ignore_ascii_case(&model_path)
            })
    }
}


#[cfg(test)]
mod species_precedence_tests {
    use super::*;
    use openzt2_game_data::species::{
        AnimalAdoptionOfferDefinition, ConservationStatus, SpeciesDocument, SpeciesFlags,
    };

    fn species(key: &str, price_marker: u16) -> Species {
        let id = AssetId::from_key(key);
        Species {
            placement_surface_policy: Default::default(),
            donation: None,
            id,
            authored_species_name: key.to_owned(),
            authored_product_name: String::new(),
            name_key: id,
            taxonomy_key: id,
            world_definition: id,
            needs: Vec::new(),
            habitat_space: None,
            adult_mass_kg: [1.0; 2],
            stage_start_days: [0.0, 0.0, 10.0, 100.0],
            lifespan_days: [100.0; 2],
            gestation_days: 5.0,
            litter: [1, 2],
            move_speed_mps: 1.0,
            swim_speed_mps: 0.0,
            appetite_per_day: 0.0,
            waste_definition: id,
            waste_interval_days: 1.0,
            waste_units: 1,
            keeper_food_definition: None,
            keeper_drink_definition: None,
            conservation: ConservationStatus::Endangered,
            flags: SpeciesFlags::ADOPTABLE,
            adoption_offer: AnimalAdoptionOfferDefinition {
                rarity_fame_percent: price_marker,
                unlock_seconds_range: [0.0; 2],
                remove_after_seconds: 0.0,
                dismiss_cooldown_seconds: 0.0,
            },
        }
    }

    #[test]
    fn catalogue_iteration_uses_the_same_winner_as_lookup() {
        let mut assets = Assets::<SpeciesAsset>::default();
        let base = SpeciesDocument {
            species: vec![species("shared", 10), species("base_only", 20)],
            ..Default::default()
        };
        let patch = SpeciesDocument {
            species: vec![species("shared", 30), species("patch_only", 40)],
            ..Default::default()
        };
        let base_handle = assets.add(SpeciesAsset::from_test_document(base.clone()));
        let patch_handle = assets.add(SpeciesAsset::from_test_document(patch.clone()));
        let handles = vec![base_handle.clone(), patch_handle.clone()];
        let by_species = base.species.iter().map(|s| (s.id, base_handle.clone()))
            .chain(patch.species.iter().map(|s| (s.id, patch_handle.clone())))
            .collect();
        let index = SpeciesAssets {
            loaded_handles: handles,
            by_species,
            ..Default::default()
        };
        let view = index.get(&assets).expect("loaded species");
        let rows = view.species().map(|s| (s.id, s.adoption_offer.rarity_fame_percent)).collect::<Vec<_>>();
        assert_eq!(rows, vec![
            (AssetId::from_key("shared"), 30),
            (AssetId::from_key("patch_only"), 40),
            (AssetId::from_key("base_only"), 20),
        ]);
        assert_eq!(view.find(AssetId::from_key("shared")).unwrap().adoption_offer.rarity_fame_percent, 30);
    }
}
