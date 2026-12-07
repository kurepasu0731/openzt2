use bevy::prelude::*;
use openzt2_game_data::{species::Sex, AssetId};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AnimalAdoptionOffer {
    pub(super) species: AssetId,
    pub(super) remaining_by_sex: [u16; 2],
    pub(super) unlock_remaining_seconds: f32,
    pub(super) remove_remaining_seconds: Option<f32>,
    pub(super) dismiss_cooldown_seconds: f32,
}

impl AnimalAdoptionOffer {
    pub const fn from_restored_adoption_offer_state(
        species: AssetId,
        remaining_by_sex: [u16; 2],
        unlock_remaining_seconds: f32,
        remove_remaining_seconds: Option<f32>,
        dismiss_cooldown_seconds: f32,
    ) -> Self {
        Self {
            species,
            remaining_by_sex,
            unlock_remaining_seconds,
            remove_remaining_seconds,
            dismiss_cooldown_seconds,
        }
    }

    pub const fn remaining_by_sex(self) -> [u16; 2] {
        self.remaining_by_sex
    }

    pub const fn unlock_remaining_seconds(self) -> f32 {
        self.unlock_remaining_seconds
    }

    pub const fn remove_remaining_seconds(self) -> Option<f32> {
        self.remove_remaining_seconds
    }

    pub const fn dismiss_cooldown_seconds(self) -> f32 {
        self.dismiss_cooldown_seconds
    }

    pub fn species(self) -> AssetId {
        self.species
    }

    pub(crate) fn remaining_for_sex(self, sex: Sex) -> u16 {
        match sex {
            Sex::Female => self.remaining_by_sex[0],
            Sex::Male => self.remaining_by_sex[1],
            Sex::Any => self.remaining_by_sex[0].saturating_add(self.remaining_by_sex[1]),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AnimalAdoptionOfferSlot {
    pub(super) offers: [Option<AnimalAdoptionOffer>; 2],
    pub(super) repopulate_after_seconds: [f32; 2],
}

impl AnimalAdoptionOfferSlot {
    pub const fn from_restored_adoption_offer_slot_state(
        offers: [Option<AnimalAdoptionOffer>; 2],
        repopulate_after_seconds: [f32; 2],
    ) -> Self {
        Self {
            offers,
            repopulate_after_seconds,
        }
    }

    pub const fn offers(self) -> [Option<AnimalAdoptionOffer>; 2] {
        self.offers
    }

    pub const fn repopulate_after_seconds(self) -> [f32; 2] {
        self.repopulate_after_seconds
    }
}

#[derive(Component, Debug, PartialEq)]
pub struct AnimalAdoptionOfferInventory {
    pub(super) slots: Vec<AnimalAdoptionOfferSlot>,
    pub(super) random_state_and_stream: [u64; 2],
}

impl AnimalAdoptionOfferInventory {
    pub fn from_restored_adoption_offer_inventory_state(
        slots: Vec<AnimalAdoptionOfferSlot>,
        random_state_and_stream: [u64; 2],
    ) -> Self {
        Self {
            slots,
            random_state_and_stream,
        }
    }

    pub fn slots(&self) -> &[AnimalAdoptionOfferSlot] {
        &self.slots
    }

    pub const fn random_state_and_stream(&self) -> [u64; 2] {
        self.random_state_and_stream
    }

    pub fn slot_count(&self) -> usize {
        self.slots.len()
    }

    pub fn offer_at_slot(
        &self,
        slot_index: usize,
        option_index: usize,
    ) -> Option<&AnimalAdoptionOffer> {
        self.slots
            .get(slot_index)?
            .offers
            .get(option_index)?
            .as_ref()
    }

    /// Map a presentation option to its stored option, retaining the two-option
    /// snapshot format. An older classic save may still contain a second offer;
    /// display it after the primary expires instead of silently discarding it.
    pub fn visible_offer_at_slot(
        &self,
        slot_index: usize,
        presentation_index: usize,
        single_offer_layout: bool,
    ) -> Option<(usize, &AnimalAdoptionOffer)> {
        if single_offer_layout {
            if presentation_index != 0 {
                return None;
            }
            return self.offer_at_slot(slot_index, 0).map(|offer| (0, offer))
                .or_else(|| self.offer_at_slot(slot_index, 1).map(|offer| (1, offer)));
        }
        self.offer_at_slot(slot_index, presentation_index)
            .map(|offer| (presentation_index, offer))
    }

    pub fn actionable_offers_for_layout(
        &self,
        sex: Sex,
        single_offer_layout: bool,
    ) -> impl Iterator<Item = (u16, &AnimalAdoptionOffer)> {
        self.slots.iter().enumerate().flat_map(move |(index, _)| {
            (0..if single_offer_layout { 1 } else { 2 }).filter_map(move |presentation_index| {
                let (_, offer) = self.visible_offer_at_slot(index, presentation_index, single_offer_layout)?;
                (offer.unlock_remaining_seconds <= 0.0 && offer.remaining_for_sex(sex) != 0)
                    .then_some((index.min(usize::from(u16::MAX)) as u16, offer))
            })
        })
    }

    pub fn actionable_offers(&self, sex: Sex) -> impl Iterator<Item = (u16, &AnimalAdoptionOffer)> {
        self.actionable_offers_for_layout(sex, false)
    }

    pub fn offer_is_actionable(&self, slot_index: usize, species: AssetId, sex: Sex) -> bool {
        self.offer_is_actionable_for_layout(slot_index, species, sex, false)
    }

    pub fn offer_is_actionable_for_layout(
        &self,
        slot_index: usize,
        species: AssetId,
        sex: Sex,
        single_offer_layout: bool,
    ) -> bool {
        (0..if single_offer_layout { 1 } else { 2 }).any(|presentation_index| {
            self.visible_offer_at_slot(slot_index, presentation_index, single_offer_layout)
                .is_some_and(|(_, offer)| {
                    offer.species == species
                        && offer.unlock_remaining_seconds <= 0.0
                        && offer.remaining_for_sex(sex) != 0
                })
        })
    }
}

#[cfg(test)]
mod classic_offer_visibility_tests {
    use super::*;

    #[test]
    fn combined_stock_count_does_not_overflow() {
        let offer = AnimalAdoptionOffer::from_restored_adoption_offer_state(
            AssetId::from_key("synthetic_stock"), [u16::MAX, 1], 0.0, None, 0.0,
        );
        assert_eq!(offer.remaining_for_sex(Sex::Any), u16::MAX);
    }

    #[test]
    fn single_offer_layout_preserves_restored_secondary_without_selecting_hidden_offers() {
        let offer = |key| AnimalAdoptionOffer::from_restored_adoption_offer_state(
            AssetId::from_key(key), [1, 1], 0.0, None, 0.0,
        );
        let first = offer("synthetic_first");
        let second = offer("synthetic_second");
        let mut inventory = AnimalAdoptionOfferInventory::from_restored_adoption_offer_inventory_state(
            vec![AnimalAdoptionOfferSlot::from_restored_adoption_offer_slot_state(
                [Some(first), Some(second)], [0.0; 2],
            )],
            [1, 3],
        );
        assert_eq!(inventory.actionable_offers_for_layout(Sex::Female, true).count(), 1);
        assert_eq!(inventory.actionable_offers(Sex::Female).count(), 2);
        assert_eq!(inventory.visible_offer_at_slot(0, 0, true), Some((0, &first)));
        assert_eq!(inventory.visible_offer_at_slot(0, 1, true), None);
        assert!(!inventory.offer_is_actionable_for_layout(0, second.species(), Sex::Female, true));
        assert!(inventory.offer_is_actionable_for_layout(0, second.species(), Sex::Female, false));
        inventory.slots[0].offers[0] = None;
        assert!(inventory.offer_is_actionable_for_layout(0, second.species(), Sex::Female, true));
        assert_eq!(inventory.visible_offer_at_slot(0, 0, true), Some((1, &second)));
        assert_eq!(inventory.actionable_offers_for_layout(Sex::Female, true).next(), Some((0, &second)));
    }
}
