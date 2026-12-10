//! Resolve the original classic Biomefx dictionary to native NIF emitters.
//! No original data is embedded: the installed archive provides the rules,
//! wrapper XML and model. Other particle keys retain their existing path.
use std::{collections::BTreeMap, path::Path};

use bevy::{asset::LoadState, prelude::*, time::Real};
use openzt2_game_assets::{
    asset_source::AssetArchives,
    effect::{ParticleEffectDocumentAsset, SpawnCompleteParticleEffectDocument},
    graphics_settings_types::{GraphicsEffectQuality, GraphicsSettings},
    model_source::native_model_source_lowering::native_model_scene_labelled_asset_path,
    scene_prefab::ScenePrefabAsset,
    source_document::{
        blue_fang_source_document_parsing::parse_blue_fang_source_document,
        ordered_source_document_types::OrderedSourceDocumentNode,
        path::AssetPath,
    },
};
use openzt2_world_state::world_spawn::{
    prefab_transform_conversion::transform_from_authored,
    world_membership_types::WorldMember,
};

const DICTIONARY: &str = "world/particlesystems/maindict.xml";

#[derive(Clone, Debug)]
struct Rule {
    graphics: Option<String>,
    ground: Option<String>,
    biome: Option<String>,
    effect: Option<(String, f32)>,
}

#[derive(Default)]
pub(super) struct ClassicParticleDictionary {
    revision: Option<u64>,
    rules: Vec<Rule>,
    scenes: BTreeMap<String, Option<Handle<ScenePrefabAsset>>>,
}

fn parse_rules(bytes: &[u8]) -> Result<Vec<Rule>, String> {
    let document = parse_blue_fang_source_document(AssetPath::new(DICTIONARY), bytes)
        .map_err(|error| error.to_string())?;
    let group = document.root.element_children()
        .find(|node| node.name.eq_ignore_ascii_case("Biomefx"))
        .ok_or_else(|| "missing Biomefx dictionary entry".to_owned())?;
    let mut rules = Vec::new();
    for node in group.element_children().filter(|node| node.name.eq_ignore_ascii_case("Conditions")) {
        // Unknown conditions must not match everything.
        if node.attribute_names().any(|name| !["graphics", "ground", "biome"].iter()
            .any(|known| name.eq_ignore_ascii_case(known))) {
            continue;
        }
        let attribute = |name| node.attribute_named_any(&[name]).map(str::to_ascii_lowercase);
        let effect = node.element_children()
            .find(|child| child.name.eq_ignore_ascii_case("BFParticleDefinition"))
            .map(|definition| {
                let wrapper = definition.attribute_named_any(&["xmlFile"])
                    .ok_or_else(|| "Biomefx definition lacks xmlFile".to_owned())?;
                let lifetime = definition.attribute_named_any(&["removeTime"])
                    .and_then(|value| value.parse::<f32>().ok())
                    .filter(|seconds| seconds.is_finite() && *seconds > 0.0)
                    .ok_or_else(|| "Biomefx definition lacks finite positive removeTime".to_owned())?;
                Ok::<_, String>((wrapper.replace('\\', "/").to_ascii_lowercase(), lifetime))
            }).transpose()?;
        rules.push(Rule {
            graphics: attribute("graphics"),
            ground: attribute("ground"),
            biome: attribute("biome"),
            effect,
        });
    }
    Ok(rules)
}

fn select_rule<'a>(rules: &'a [Rule], graphics: &str, biome: Option<&str>, water: bool) -> Option<&'a Rule> {
    let ground = if water { "water" } else { "land" };
    rules.iter().filter(|rule| {
        rule.graphics.as_deref().is_none_or(|value| value.eq_ignore_ascii_case(graphics))
            && rule.ground.as_deref().is_none_or(|value| value.eq_ignore_ascii_case(ground))
            && rule.biome.as_deref().is_none_or(|value| biome.is_some_and(|biome| value.eq_ignore_ascii_case(biome)))
    }).max_by_key(|rule| {
        // More specific conditions override defaults, including empty
        // low-quality rules. In a tie prefer the water/ground condition:
        // a submerged foot in desert should splash rather than raise sand.
        let specificity = u8::from(rule.graphics.is_some())
            + u8::from(rule.ground.is_some()) + u8::from(rule.biome.is_some());
        (specificity, rule.ground.is_some())
    })
}

fn model_reference(node: &OrderedSourceDocumentNode) -> Option<&str> {
    if node.name.eq_ignore_ascii_case("BFSceneGraphComponent") {
        return node.attribute_named_any(&["modelfile"]);
    }
    node.element_children().find_map(model_reference)
}

impl ClassicParticleDictionary {
    fn refresh(&mut self, archives: &AssetArchives) {
        let revision = archives.revision();
        if self.revision == Some(revision) {
            return;
        }
        self.revision = Some(revision);
        self.scenes.clear();
        self.rules = match archives.read_source(Path::new(DICTIONARY))
            .map_err(|error| error.to_string()).and_then(|bytes| parse_rules(&bytes)) {
            Ok(rules) => rules,
            Err(error) => {
                warn!(%error, "Classic particle dictionary unavailable");
                Vec::new()
            }
        };
    }

    pub(super) fn resolve(
        &mut self,
        archives: &AssetArchives,
        server: &AssetServer,
        settings: Option<&GraphicsSettings>,
        biome: Option<&str>,
        water: bool,
    ) -> Option<(Handle<ScenePrefabAsset>, f32)> {
        self.refresh(archives);
        let graphics = if settings.is_some_and(|settings| settings.effects == GraphicsEffectQuality::Low) {
            "low"
        } else {
            "high"
        };
        let (wrapper, lifetime) = select_rule(&self.rules, graphics, biome, water)?.effect.as_ref()?;
        let lifetime = *lifetime;
        let handle = self.scenes.entry(wrapper.clone()).or_insert_with(|| {
            let result = (|| {
                let bytes = archives.read_source(Path::new(wrapper)).ok()?;
                let document = parse_blue_fang_source_document(AssetPath::new(wrapper), &bytes).ok()?;
                let reference = model_reference(&document.root)?;
                let model = archives.resolve_model_reference(Path::new(wrapper), reference)?;
                Some(server.load(native_model_scene_labelled_asset_path(&model.to_string_lossy())))
            })();
            if result.is_none() {
                warn!(%wrapper, "Classic particle wrapper has no resolvable model");
            }
            result
        }).as_ref()?.clone();
        Some((handle, lifetime))
    }
}

#[derive(Component)]
pub(super) struct ClassicOneShotEffect {
    scene: Option<Handle<ScenePrefabAsset>>,
    loading_timeout: Timer,
    lifetime: Timer,
}

pub(super) fn queue_one_shot(
    commands: &mut Commands,
    root: Entity,
    scene: Handle<ScenePrefabAsset>,
    lifetime: f32,
    transform: Transform,
) {
    commands.spawn((
        Name::new("classic dictionary particle effect"),
        WorldMember { root },
        transform,
        Visibility::Inherited,
        ClassicOneShotEffect {
            scene: Some(scene),
            loading_timeout: Timer::from_seconds(5.0, TimerMode::Once),
            lifetime: Timer::from_seconds(lifetime, TimerMode::Once),
        },
    ));
}

pub(super) fn hydrate_and_retire_classic_one_shot_effects(
    mut commands: Commands,
    real: Res<Time<Real>>,
    server: Res<AssetServer>,
    scenes: Res<Assets<ScenePrefabAsset>>,
    effects: Res<Assets<ParticleEffectDocumentAsset>>,
    mut pending: Query<(Entity, &mut ClassicOneShotEffect)>,
) {
    for (entity, mut instance) in &mut pending {
        let Some(handle) = instance.scene.as_ref().cloned() else {
            if instance.lifetime.tick(real.delta()).is_finished() {
                commands.entity(entity).despawn();
            }
            continue;
        };
        if instance.loading_timeout.tick(real.delta()).is_finished()
            || matches!(server.get_load_state(handle.id()), Some(LoadState::Failed(_))) {
            commands.entity(entity).despawn();
            continue;
        }
        let Some(scene) = scenes.get(&handle) else { continue; };
        let document = scene.canonical_scene_prefab_document();
        // Each native emitter is already lowered into a labelled particle
        // document. Preserve the native node transforms rather than guessing
        // the NIF block numbers or substituting a fabricated particle.
        let mut stack = vec![(0usize, Transform::IDENTITY)];
        let mut visited = std::collections::BTreeSet::new();
        let mut emitters = Vec::new();
        while let Some((index, parent)) = stack.pop() {
            if !visited.insert(index) {
                continue;
            }
            let Some(node) = document.entities.get(index) else { continue; };
            let transform = parent.mul_transform(transform_from_authored(&node.transform));
            for effect in &node.effects {
                if let Some(handle) = scene.loaded_particle_effect_asset_handle(effect.effect) {
                    emitters.push((handle.clone(), transform));
                }
            }
            stack.extend(node.children.iter().map(|child| (*child as usize, transform)));
        }
        if emitters.is_empty() || emitters.iter().any(|(handle, _)| matches!(server.get_load_state(handle.id()), Some(LoadState::Failed(_)))) {
            commands.entity(entity).despawn();
            continue;
        }
        if emitters.iter().any(|(handle, _)| effects.get(handle).is_none()) {
            continue;
        }
        for (particle_effect_asset, effect_transform) in emitters {
            openzt2_game_assets::effect::effect_instance_spawning_and_preparation::spawn_complete_particle_effect_document(&mut commands, &SpawnCompleteParticleEffectDocument {
                particle_effect_asset,
                parent_entity: Some(entity),
                inherit_parent_rotation: true,
                effect_transform,
                manual_particle_count: 0,
            });
        }
        instance.scene = None;
    }
}

#[cfg(test)]
mod classic_particle_dictionary_tests {
    use super::*;

    #[test]
    fn dictionary_prefers_specific_rules_and_preserves_empty_low_quality_states() {
        let rules = parse_rules(br#"<BFParticleDictionary><Biomefx>
            <Conditions/>
            <Conditions graphics="high"><BFParticleDefinition xmlFile="dust.xml" removeTime="2"/></Conditions>
            <Conditions graphics="low" ground="water"/>
            <Conditions graphics="high" ground="water"><BFParticleDefinition xmlFile="splash.xml" removeTime="1.32"/></Conditions>
            <Conditions graphics="high" biome="desert"><BFParticleDefinition xmlFile="sand.xml" removeTime="1.32"/></Conditions>
            <Conditions graphics="high" biome="tundra"><BFParticleDefinition xmlFile="snow.xml" removeTime="1.32"/></Conditions>
            <Conditions graphics="high" unknown="true"><BFParticleDefinition xmlFile="wrong.xml" removeTime="2"/></Conditions>
            </Biomefx></BFParticleDictionary>"#).expect("dictionary");
        let selected = |graphics, biome, water| select_rule(&rules, graphics, biome, water)
            .and_then(|rule| rule.effect.as_ref()).map(|(path, _)| path.as_str());
        assert_eq!(selected("high", Some("grassland"), false), Some("dust.xml"));
        assert_eq!(selected("high", Some("DESERT"), false), Some("sand.xml"));
        assert_eq!(selected("high", Some("tundra"), false), Some("snow.xml"));
        assert_eq!(selected("high", Some("desert"), true), Some("splash.xml"));
        assert_eq!(selected("low", Some("desert"), true), None);
        assert_eq!(selected("low", None, false), None);
    }
}
