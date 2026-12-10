# Classic compatibility development plan

Goal: run the legally installed Japanese 2004 base game in OpenZT2 on modern Windows, with the core zoo-building, management, animal simulation and save/load loop. Do not optimize for commit count.

## Current working constraints

- Do not initiate builds, workflow dispatches, or compiled tests until the owner requests them. Use ordinary commit messages with [skip ci]; the classic native workflow is opt-in.
- Preserve original game archives and saves. Do not commit original proprietary asset contents or user paths.
- Prefer independently reviewable changes with regression coverage in the same commit. Register relevant filters in classic_regressions.py for eventual verification.
- Treat prior successful CI as evidence only for its exact revision. Static review is not a passing test.
- Avoid speculative asset substitutions or silently discarding unsupported saved state. Preserve UC and mod behavior; scope classic-only changes when appropriate.

## Baseline

- Last successful Windows CI known on 2026-12-08: 1307185204175a326d8353647fab4ecc5a9a9c58 (run 48015587294).
- Seven subsequent commits through b377c6a61c5307811121b170ac381db47f023dbd are unbuilt: script/model reference resolution and original save catalogue handling.
- Earlier observed issues already have candidate fixes: legacy XML syntax, missing expansion cursor modes, child-form placement dimensions, archive aliases/cache. They still need in-game confirmation.
- Input evidence: owner's original Japanese base-game asset inventory and extracted text definitions, and prior runtime log; no redistribution.

## Prioritized work

| Area | State | Next evidence / work |
| --- | --- | --- |
| Asset resolution and XML | In progress | Audit exact-path versus basename precedence, loose files, known missing references, parser edge cases. Review existing substitutions against actual inventory. |
| Original saved games | In progress | Review clock, finance, status and catalogue validation. Do not invent actor continuation fields: original actor-rich saves are needed before implementing them. |
| Animal simulation | Review pending | Compare authored behavior conditions, needs, species/sex/age and resource consumption with supported runtime paths. |
| Guests/staff | Review pending | Check job selection, service and navigation state, cleanup, admission and transactions against definitions. |
| Building/terrain/economy | Review pending | Inspect placement validation, gate/path topology, rollback and monthly accounting. |
| Scenarios/tutorial | Review pending | Map authored Lua functions and bindings to implemented APIs, avoid assuming an unsupported function's semantics. |
| Japanese UI/media | Review pending | Check language fallback, encodings, reference gaps. Rendering/audio fidelity requires runtime testing. |
| Cross-edition regression review | Review pending | Review changes for UC/mod compatibility, record exact test filters and remaining assumptions. |

## Validation backlog (no builds yet)

1. Review all changes since the baseline and run registered regression filters in a requested Windows build.
2. Launch Japanese base game, load menu and a freeform map; inspect missing required assets and errors.
3. Place paths, fences/gates and facilities; adopt animals; run time; check keeper/guest work and finances.
4. Save/reload an OpenZT2 zoo, including animals and active simulation; compare state. Test original save import only with supported data, retaining original files.
5. Check tutorials/campaigns, Japanese text, cursor, audio and terrain/asset rendering. Validate proposed visual substitutions or revert them if incorrect.
6. Verify UC/mod regressions separately where data is available.

## Stopping rule

Continue with evidence-supported, bounded changes while tool access and context allow. Record unresolved blockers and review checkpoints. Stop when only runtime validation or missing evidence remains, or when execution limits require a handoff. No artificial commit quota.

## Review checkpoint — 2026-12-08

- Rechecked the original inventory for staff/jungle gate posts, shared crate icon and recyclables icon. The previously selected replacement paths exist; visual equivalence remains unverified. No additional speculative substitutions.
- Strict XML parser scan of the supplied extracted XML-like definitions found four error classes: unbound prefix in feedback, unquoted fence attribute, adjacent rock attributes and raw less-than in hotkeys. Existing repair tests cover these patterns; no claim of compiled test success.
- a22f1ff / e708b98: exact installation-root files now outrank archive basename aliases, including previously cached alias bytes. Exact archive paths still outrank loose duplicates. Regression registered.
- 80eeeaaf: bounded entity scan avoids quadratic searching on consecutive raw ampersands. Existing XML filter includes added text-preservation regression.
- b44abee: saved/world.zt2 no longer silently merges repeated roots or trims trailing corruption. Existing XML filter includes added rejection regression. Need a real original save to check compatibility with intentional trailing bytes.
- 1203660: prevent negative active-visitor counts and backward month updates in finance history; regression registered.
- Next: continue static review of finance and saved clock/status, then animal behavior/guest/staff authored definitions. Actor-rich original saves remain unavailable; defer actor-state import rather than invent fields. Revisit exact/loose lookup precedence in higher-level resolvers and optional missing visuals if supported by evidence.
- All checkpoint changes are unbuilt and use skip-ci commits.

## Review checkpoint — saved finances and animal consumption

- 06a12cf: index saved component month records once, rather than repeatedly scanning them; reject malformed/duplicate keys across all components. This intentionally tightens input validation. 9e62e08: reject negative admission prices before snapshot conversion (negative zoo cash remains representable). Both regression filters registered in 6b27901.
- 8303205 / 6b27901: animal food/drink completion now rechecks the source's WorldMember against the acting animal's world, in addition to existing type/content checks. Added a synthetic same-world/cross-world regression; staff refills are unchanged.
- Reviewed animal task selection, runtime candidate facts, cooldowns, welfare calculations, container hydration and food-level application. No speculative changes to native task scoring/need thresholds.
- Evidence limitation: the supplied file list contains 235 .tsk entries, 78 .beh entries, 205 .bfm entries and 62 .zt2 entries (including maps). The ZIP exports XML but not these files. Their contents are needed for authoritative task/animation and original save continuation comparisons. Do not treat the inventory alone as evidence of their internal semantics.
- Original gate/crate/recyclables alias targets exist in the supplied inventory, but visual fidelity still needs runtime confirmation.
- Next: inspect source-definition inheritance and authored need initialization against available animal XML; review staff/guest policy definitions. Defer deeper task semantics until actual .tsk/.beh source is available. Review existing native snapshot restoration separately from original save import.
- All changes in this checkpoint are uncompiled and use skip-ci commits.

## Review checkpoint — animal need initialization and updates

- 9b00b3f / b00b13c: absolute reproduction need writes are applied in message order rather than converted to multiple deltas against the same initial value. Shared helper also handles other absolute needs; regression covers last-write-wins, trigger preservation and clamping.
- 68ec641: threshold notification comparisons use the original Q16 value, not truncated permille, matching the existing trigger state boundaries. Added a fractional-boundary regression.
- 228446e: old native snapshots missing reproduction need replay the initial welfare draws before sampling reproduction, without altering restored welfare values. Initialize the reproduction trigger from the sampled value. Clamp sampling bounds to canonical wellness range.
- e1effd8: added both test-module filters to deferred classic regressions.
- Evidence: these issues are identifiable from the existing canonical runtime contracts; no new claim of original-game behavior fidelity. Need timing, score policy and native task semantics remain unchanged.
- Next: check species-definition inheritance and authored need coverage, then guest/staff policy and task lifecycle. Full original .tsk/.beh contents and actor-rich saves remain evidence gaps.
- All checkpoint changes uncompiled, no CI requested.

## Review checkpoint — staff assignment and job ownership

- ef0e4ed: clear staff assignment area/target relationships that belong to a different world, preserving valid same-world relationships. Regression added.
- 8bb8303: staff job claims require job, target and worker to share the same world; spatial proximity alone cannot qualify a worker.
- 639eb47: cancellation detects world changes; invalid reciprocal claims release the worker while preserving a valid request, and a request whose target changes worlds is removed. Regression covers both paths. Legacy test jobs without membership retain prior cleanup behavior.
- adc11c9: zoo-staff now has explicit deferred regression filters rather than compile-only coverage.
- Reviewed guest target indexing and task-target loss. Selection is world-indexed, but execution-time target ownership needs further review; no visitor changes in this checkpoint.
- Reviewed species need inheritance. Optional reproduction currently discards all lowering errors; distinguish absent optional data from malformed authored data in a future review, after checking original XML. Do not infer inheritance semantics without evidence.
- Next: guest target lifecycle / service transactions, staff job request index and cancellation timing, then species inheritance verification. No build or compiled tests requested; cross-world behavior requires runtime validation.

## Review checkpoint — guest destination and active task ownership

- ab02da9: before an arrival can create a service request or viewing observation, require the destination to belong to the guest's world and not be crated. Also recheck the intended animal's world and crate status. Regression checks cross-world and crated facilities do not allocate a service sequence; existing valid arrival fixture updated with world membership.
- b9b2aba: active guest tasks fail through the existing authored failure path when a non-self target is missing, belongs to another world, or is crated. Synthetic regression covers all three cases and the valid case.
- 408db4f: registered new guest task and existing navigation ownership test filters.
- Reviewed observation revocation: existing lifecycle already checks observation ownership and world identity. Avoided duplicating those checks. Admission/exit route lifecycle and actual service payment ownership still require separate review; no claim that all guest transaction paths are covered.
- Next: review service request/reservation cancellation and payment idempotency, then guest departure and staff request coalescing. Continue original species definition review when evidence is available.
- All changes are uncompiled; no build or workflow dispatch.

## Review checkpoint — timed facility service and payments

- 4aa41ed: coalesce duplicate departure and guest-removal notifications before returning capacity and inventory. Remove abandoned payment operations during cancellation. Added a two-customer stock regression.
- eb50e9b: require the exact in-flight operation and reservation identity for successful/rejected payment callbacks. Ignore duplicate results within a batch. Regression covers stale and repeated results for both success and rejection.
- 1aa7e70: authenticate timer-owned payments before changing any balance; require matching current reservation, finished progress, in-flight operation, live facility definition, payment kind and same-world membership. Other transaction owners retain their existing paths. Added a debit/credit regression.
- af8168d: check facility identity and world before free or paid timed completion, cancel invalid reservations instead of issuing payment or service rewards. Added free-service regression.
- a2e6824: check world membership and crate status before acquiring timed service capacity. Added reservation regression and updated existing fixtures.
- 4267e40: register the economy crate and relevant test filters for the next explicitly requested build.
- Remaining: audit immediate customer despawn (removed components may no longer expose reservation data), facility replacement/inventory reconciliation, guest exit lifecycle, and staff request coalescing. Changes here cover live customer cancellation, not every destructive removal path. All changes uncompiled; no build or CI dispatch requested.

## Review checkpoint — direct removal, gate payments and staff request indexing

- 95cabd4: add a Despawn<ServiceReservation> observer to release stock/capacity when a customer is deleted directly, and remove its pending payment operation. Ordinary completion/cancellation removes the reservation before despawn. The pinned Bevy revision's lifecycle definitions explicitly expose this event before component removal. Added a direct deletion/normal cancellation regression; runtime observer ordering remains unverified.
- 68e9ae9: authenticate gate-payment operations against the guest's current arriving phase and world membership before any balance changes. Reject competing admission operations for an already-paid guest in the same settlement batch. Other admission-kind transactions without a gate-operation owner keep their existing semantics. Added regression with stale phase, stale world and duplicate operations.
- 488eec0: index existing valid staff requests once per nonempty batch rather than scanning them for each incoming request. Cross-world stale jobs cannot suppress a replacement; preserve first-seen spawn order, per-token coalescing and max urgency. Added regression.
- Register gate and staff regression filters; the direct-despawn test is covered by the existing classic_service_cancellation_tests filter.
- Still unresolved: exact finance counting of visitors refused entry versus admitted visitors, and facility inventory reconciliation after definition replacement. Admission/exit save-state schema and guest departure consumers require review before changes. No claim that all lifecycle paths are repaired.
- Next: review guest departure accounting and then construction/terrain placement validation. Prioritize the classic map load/runtime path when runtime becomes available. No builds or compiled tests run.

## Review checkpoint — construction state and terrain bounds

- 935791b: ignore repeated history records for an already retained transaction, preserve redo branch, and validate undo cursor and expected transaction state. Added two regression tests.
- 5c48026: accept domain acknowledgements only in the Applying/RollingBack phase matching their application. A stale acknowledgement before payment authorization cannot satisfy a pending domain. Added regression.
- 4f944ee: construction payment result handling now checks purpose and current phase/application for both accepted and rejected transactions, deduplicates result operation IDs within the batch. Added stale and duplicate rejection regression. Same-purpose replays with a distinct live operation and settlement-side authorization still need review.
- 84e14dd: validate terrain rectangles against both chunk axes before any sample or water writes, not merely their data lengths. Added valid/invalid rectangle regression.
- Added construction and terrain regression filters for a future requested build.
- Guest departure accounting still needs a reliable distinction between admitted guests and refused gate arrivals across snapshot restoration. Do not introduce a transient marker that silently changes accounting for existing saves.
- Next: inspect topology and placement preparation/application, gate/path connectivity, and terrain live-edit rollback. Review how multiple deltas to the same chunk interact with deferred insertion, and how rejected rollback acknowledgements recover. Return to guest accounting once existing save-state contracts are understood.
- All changes are uncompiled; no build or workflow dispatch requested.

## Windows validation checkpoint

The owner has authorized resuming builds for the upcoming hands-on test. Freeze feature changes at the current checkpoint; run the classic fast Windows portable build with the accumulated regression suite. The previous regression runner contract hard-coded eight packages and staff compile-only coverage; update it to validate the expanded required groups before triggering CI. Treat the resulting artifact as usable only after CI succeeds; prioritize compile and test failures before further feature work.

## CI repair checkpoint

Run 48080657069 reached Rust compilation but failed with E0282 in the saved-world catalogue reader. The byte text wrapper already dereferences to a byte slice; remove the ambiguous AsRef conversion (adb4a2c). Restart the classic fast Windows validation. No runtime claim until it passes.

## Hands-on gameplay checkpoint — HUD restored; incomplete catalogue and audio

Owner confirmed HUD rendering after dbd8bb9. Latest runtime log (test 5) shows the world and catalogue placement previews operating, and owner reports audible ambience but missing effects. Screenshot shows empty catalogue icon region, missing names and duplicated Japanese month suffix. Owner additionally reports trees switching to detailed LOD too close to the camera.

- 1d37075: normalize the exact shipped Japanese month/year format whose month abbreviation already contains 月; resolve absent entityname base keys via authored _stt variants, preserving exact keys. Regression uses Japanese calendar and separate month source documents. Original ATM binder references entityname:atm, whereas Japanese strings provide entityname:atm_df, entityname:atm_stt and entityname:atm_ltt.
- c5f796e: resolve classic UI single-clip sound names using ui/sound/config.xml and selected archives. Original uiclick -> ui_click_primary.wav, uitab -> ui_checkbox_uncheck.wav; both clip paths exist in provided inventory. Existing UI visual player uses direct clips, so per-cue gain, multi-variant/looped playback and placement cue paths are not certified by this change.
- 13a34b6: hydrate authored catalogue visual layers using the authored crop and stretch destination; supply missing absolute-fill nodes and diagnose unbound textures/visuals. Original adopt template uses 57x48 source rectangles in a four-state texture. This is a targeted rendering fix; runtime icon restoration remains to be tested.
- d32f719: preserve entity UIHelpInfo long-tooltip keys and verify species offer lowering. No claim that all description panel bindings exist.
- LOD: original foliage XML includes AcaciaCaffra switch="0 12 24 60", Birch switch="0 20 60" minSwitch="0 0 60", Maple switch="0 15 25 60". Current projection uses embedded NIF near/far ranges, camera depth, transform scale and fixed quality factors. Original world/lodScales.xml has 22 threshold rows; exact runtime FPS/detail semantics are not established. Log decoded foliage ranges to compare against authored switch values; do not arbitrarily retune LOD distances yet. The uploaded analysis ZIP contains XML and path inventory, not NIF binaries.
- Next verify catalogue icons/names, button clicks, placement sound, Japanese date and foliage range diagnostics on Windows. Remaining layout and LOD policy work depends on runtime results. Register new regression filters and trigger one fast Windows build.

## Runtime checkpoint — test 6 (2026-12-09)

- 7e07794: base-game catalogue rows were still hard-wired to the later purchaseicon template. The supplied classic UI archive has adopt.xml and no purchaseicon.xml. Select the available adopt template when purchaseicon is absent, both during row fragment collection and typed lowering; preserve the expansion template when present. Added regression coverage for both stages.
- 1d3b9f0 and follow-up: play the authored generic placement cue after a successful object creation/relocation construction commit, not previews or unfinished domain changes. Add tests for unrelated transactions and duplicate success messages. Distinct fence/path/building sound selection remains open.
- Classic foliage NIFs have different embedded ranges from the matching binder switch values (test 6: acacia 0/5/10/13 vs XML 0/12/24/60; trembling aspen 0/10/15/20 vs XML 0/13/25/60). Apply nominal XML switches only for a corresponding classic foliage model with one complete matching ordinal group, preserving final NIF range. Fall back on missing or incompatible data. This interprets switch as each level's lower bound; original adaptive lodScales/minSwitch semantics and visual comparison remain unverified.
- Test 6 also exposed photo Lua getType and other API gaps; not addressed in this checkpoint. No proprietary model or audio data committed.
- Request classic fast Windows build; verify catalogue row rendering, generic placement sound and tree LOD transition in hands-on testing.

## Startup audio and schedule warning follow-up (2026-12-09)

- The supplied Japanese classic inventory (18 archives, 16,294 listed files, no export errors) lacks all 11 distinct WAV paths from the startup warning list. Eight animal recordings are genuinely missing by exact path, and no exact equivalent has been established. Keep their warnings and skip those variants; do not invent vocalizations or modify proprietary assets.
- The three `tmp/motd*.wav` paths are authored as web message audio in the original UI configuration and are absent from the installation. Missing temporary cache entries now log at debug; existing files still play. Known black-rhinoceros `mindist` correction now logs at info.
- Classic Ibex/Jaguar XML refers to six medium/large grass/dirt/snow footstep tags with no matching factory in the exported XML. The inventory contains all twelve shared soft/hard paw recordings for these surfaces. Added a lower-precedence classic-only fallback for unresolved tags; authored playable cues win, missing recordings remain unresolved. Surface and intensity are matched, but mixing and choice of recording are an approximation, not verified original-game behavior.
- Removed redundant parent membership for eleven environment systems and four UI systems (construction undo, admissions toggle, two research projections), keeping the existing inner sets, ordering and state conditions.
- Added and registered regression tests for temporary audio classification and the footstep fallback. Rust compilation, CI and Windows playback/schedule-warning verification are pending; no new binary has been produced at this checkpoint.

## Hands-on test 7 — reporter-first checkpoint (2026-12-09)

Owner confirms catalogue item rows now appear and interactive object placement is possible. Reported defects, deliberately deferred until reporting is easier:

- Guest heads missing.
- Incorrect shop signage.
- Coarse terrain textures.
- Awkward camera controls.
- Cannot enter guest first-person view.
- Incorrect item textures in the details panel.
- Too few sound effects.

The portable Windows test package now includes Start-TestPlay.cmd, a PowerShell launcher, Japanese instructions and the build commit. The opt-in runtime recorder captures category markers, game-window screenshots, selected catalogue/entity IDs, camera pose/mode/rig, pointer actions, frame timing, authored UI activations, audio requests and asset loading failures with a bounded 60-second/2048-event history. The launcher retains stdout/stderr and binary SHA-256, and compresses the session after game exit. No raw keyboard text, desktop capture, proprietary game file copies or upload. Actual sound playback, full audio/video capture, optional free-text tagging, automatic exhaustive item placement and screenshot comparison are not implemented by this checkpoint. The existing mod-audit animal batch is a separate feature and is not an exhaustive classic catalogue tester. Validate the new reporter's regression tests and Windows portable package, then check hotkeys, screenshots, logs, ZIP generation and runtime overhead on the owner machine before expanding the automation.

## First live Test Reporter session (2026-12-09, build 0cd2b18)

- Owner submitted only the generated session ZIP. Normal process exit (0), duration 6m31s, 15/15 screenshots and state files; all screenshots 3840x2160. Categories: render 10, texture/UI 2, simulation 3. Report-time FPS samples 59.9–60.2, not a full-session performance benchmark. ZIP about 70.4 MiB.
- Cursor-centred inspection: 0001 hedge details preview appears cropped; 0002–0004 hedge ends/segments have conspicuous white surfaces; 0005 facility UI/texture report (exact target uncertain); 0006 photo booth vendor missing (owner correction); 0007 cart vendor missing (owner correction); 0008 shop sign displays malformed black mark; 0009 building roof/material report (exact intended appearance uncertain); 0010 animal food panel empty; 0011 bear behavior; 0012 tree foliage appearance; 0013 visibly headless guest; 0014–0015 abnormal animal movement (owner clarification; motion cannot be inferred from still images). Static screenshots cannot certify the intended behavior of the simulation reports. These are observations and investigation candidates, not established causes.
- Startup warning fixes validated: no redundant hierarchy, no missing web-message WAV or missing footstep cue warnings; six classic shared footstep fallback definitions registered, known rhinoceros correction at INFO. Nine remaining missing animal WAV warnings (eight distinct paths). Actual audible playback still unverified.
- 59 ERROR entries, all 'Path not found: biomefx', beginning late in the session and repeating approximately every 0.67s. Investigate the originating request and original classic asset inventory; do not assume it causes animal pose or terrain issues. 37 WARN lines including known model/texture gaps.
- Reporter follow-up: cursor coordinates align with 4K screenshot pixels in this session. Capture optional explicit target/hovered asset and current world definition names, add a non-destructive cursor marker or crop, compress screenshot bundles, and prevent noisy repeated UI events from evicting useful action history (report 0014 nearly at 2048-event cap). Audio request capture is not proof of audible output. No camera/first-person-specific or audio-specific marks in this session; no camera mode request observed in its reports. Keep earlier user-reported camera/audio defects open.
- Prioritize guest head assembly, vendor attachment and shared NIF geometry/material fidelity (hedge, shop signage), UI preview/crop and animal panel bindings, then terrain, simulation, camera and audio. No gameplay source fix is claimed in this analysis checkpoint.

## Test 7 — first gameplay correction batch

- 2e98191: restore required authored vendor actor attachments with Vendor/Link_Vendor and postype=use. The original photo booth and vendor cart binders use this pattern. Preserve exclusion of unrelated actors, optional binders and state-controlled attachments. Existing parented-binder test now checks the required vendor scene and preserves optional exclusion; 04f85b7 registers the test in classic CI. Windows appearance and vendor animation are unverified.
- 20e3bf4: reclaim pending particle effect entities when their asset load has terminally failed. This addresses failed-request retention, not the underlying biomefx lookup.
- Original world/particlesystems/maindict.xml defines Biomefx as a conditional dictionary key, not a file. The supplied classic inventory contains the four NIF models referenced by the Dust, Sand, Snow and Splash XML wrappers. Runtime currently loads literal animation effect keys as assets. Next implement dictionary condition selection and NIF particle scene emission with lifetime management; do not silence the error or assume it explains animal movement.
- Guest head: original guest records attach headObj to Link_Head. Existing static named-binder lowering already handles these head declarations; inspect resolved scene, socket visibility and animated-joint binding rather than assuming the vendor filter explains the head loss.
- Still open: white hedge faces and preview crop, shop signs and other material rendering, terrain detail/foliage, catalogue details/food panel, camera input and guest view, sound coverage, and animal movement (0011, 0014, 0015). Motion and sound require additional runtime evidence. No blanket fixes or original game asset copies.
- Source changes and regression registration committed; compiled tests and Windows validation have not been run in this checkpoint. Do not label issues as verified fixed until the relevant runtime checks pass.

## Test 7 — guest heads and animated bounds follow-up

- e4b358a: fix parented binder model inheritance. The supplied classic YoungMale_01/02 and YoungFemale_01/02 XMLs override head binder texture data without specifying a model; the parent family defines headObj and Link_Head. Resolve the first actual presentation component through the matching family binders while retaining explicit most-specific optional exclusion. Added a synthetic family regression. Also fix the previous vendor regression's String argument type.
- 47cd64f, 82412fb, d45c380: a NIF body has static prefab sockets and the NIF skin converter also exports unweighted Link_Head nodes as named glTF joints. Prefer the latter; a static socket remains provisional until the named socket appears, and the same holder is reparented. A regression covers the late-loading named joint. This is a code-level attachment correction, not proof of the cause of every headless visitor. The original model binaries are not in the analysis export.
- 1ac73c5: derive skin render bounds from the same bone-LOD-selected skin instance as the NIF geometry lowerer, including the disabled-shape case. This removes a concrete mismatch but does not establish the cause of reports 0014/0015.
- ca2b548: register the head inheritance and node attachment tests in the classic CI runner (including openzt2_world).
- Rechecked original maindict.xml: Biomefx has explicit graphics, ground=water, biome=desert/tundra conditions, with empty low-quality states. XML wrappers point to Dust/Sand/Snow/Splash NIFs and declare particle components; dictionary routing and timed NIF particle emission still need implementing. No substitution or warning suppression applied.
- Shop sign XML selects idle/used models via BFGPhysAnimController; current controller lowering already recognizes these states. The screenshot's incorrect sign appearance is not yet explained. Continue inspecting NIF material/texture bindings, terrain detail, camera and first-person controls, and other open reports.
- No Rust compiler available in this chat environment. Source changes committed; compiled regression tests and Windows build/runtime checks are pending. Do not treat the guest head issue or animal animation issue as closed.

## Test 7 — native material and texture compatibility follow-up

- 80a05c4: native evaluated NIF materials passed raw DDS paths directly to Bevy while the compatibility image loader is registered for z2dds. Normalize native material parameter and public texture-binding paths through the existing compatible-image path selector, preserving other formats. Archive reader already resolves z2dds to the original DDS source.
- f9f3e68: fix mixed point/linear filtering being mistaken for anisotropic filtering by a bitwise OR of enum values. Clamp mip range when D3D mip filtering is NONE; use linear mip filtering with enabled anisotropy to satisfy wgpu sampler requirements, limiting anisotropy to 16. c012674 adds sampler regression coverage.
- 38c9a05 and 3384e3a: report unresolved native texture slots with model, geometry block, source reference and role. Explicit missing external base textures are WARN so the ordinary test-play log captures them; other unresolved slots remain DEBUG. Preserve existing optional-slot behavior, do not substitute a fabricated image.
- 287d970 and 9216848: image alias normalization/idempotence regression and registration of image/sampler filters in the classic regression runner.
- These are concrete shared rendering fixes, not proof that report 0002–0004 hedge faces or 0008 sign now match original appearance. The original NIF and DDS binaries are not included in the earlier analysis export. Terrain uses a separate presentation pipeline; its reported quality and the other unresolved defects remain open. Next inspect terrain texture preparation, UI preview and immersive-mode routing.
- Rust tests and Windows build/runtime verification not run in this batch; continue accumulating source changes as requested.

## Test 7 — terrain surface, first-person entry, catalogue preview follow-up

- 5a56e8d / 188be01: classic terrain's base surface used point filtering and disabled the detail stage, despite the supplied original world/terrain.xml specifying world/terrdetail.tga and detailTextureRepetition=0.4. Restore the detail slot using UV1 and linear sampling; the composed base surface uses bilinear sampling. Keep the decal filtering policy unchanged. Added a material-source regression. Detail modulation follows the existing renderer convention; native visual parity is not established. Composed surface resolution and graphics-quality switching are unchanged.
- 6dfbfa6: the supplied classic world/cameras/fpscam.xml uses BFAboveGroundFitComponent with no landMaxAccel, but the walking avatar requires positive NavAgent acceleration. Supply a legacy-only missing-value fallback using a 250 ms ramp to the authored movement speed (5 m/s yields 20 m/s²). Preserve an explicit authored value. This addresses the super-staff walking entry rejection, not necessarily every selected-guest view or overhead camera control problem. Added a synthetic camera lowering regression with both absent and explicit acceleration.
- 6697e4a: increase the catalogue preview render target from 97x85 to 388x340 while retaining the authored virtual sub-camera view dimensions and offset. This improves raster density for high-resolution output at the cost of 16 times the preview pixel count, not the full scene pixel count. Original framing, texture assignment and missing preview attachments remain separate concerns; verify the actual image and performance on Windows.
- 2161a09: capture immersive-mode entry requests, successful entry, rejection reason and exit in opt-in Test Reporter; rejection is also written to the ordinary test-play log. No user workflow changes.
- 6ab4503: register classic terrain material and first-person camera regression filters.
- Remaining: verify vendor/head attachment, NIF material fixes, terrain and walking view together in the next build. Investigate overhead camera input, actual selected-guest view, food information panel, animal motion, sound coverage, foliage and Biomefx dictionary effects separately. Source-only changes; compiled tests and Windows runtime verification have not been performed.

## Test 7 — camera wheel, sound sampling and selected animal motion

- c6b8f61 / 90865c8: wheel zoom used a full-frame rate even for the final partial tick. Consume only the remaining fraction, reject non-finite input and non-positive frame durations, and retain reversal behavior. Tighten the regression to exact integrated impulse at 30/60/144/240 Hz and adjust the previous five-frame overshoot expectation from 5.0 to 4.8 m at the test tuning.
- 8499247 / 1a2be56: animation sounds previously supplied the same clip-local timestamp as their entire selection seed, so loops and multiple animals could always pick the same variants. Mix a system-local event sequence, emitter ID and timestamp with a 64-bit avalanche finalizer. The resulting selection remains deterministic for a given event sequence, not across arbitrary different entity allocation/scheduling.
- 3d18318: weighted sound selection excludes nonpositive/nonfinite weights and uses strict interval boundaries, including a last-positive-only rounding fallback. Added regression for zero-weight entries. This improves variation correctness, not the coverage of missing audio events or source WAVs.
- db94985: register camera calculation, audio weight and animation sound selection regression filters in classic CI.
- 252fb9d / b2faa6b: opt-in Test Reporter samples selected animals at up to 10 Hz into a separate 15-second/150-sample ring and includes it in simulation reports. Captures transform, velocity, steering, destination, route cursor, next waypoint, locomotion mode and resolved animation controller clip/generation/playback position. Selection is required; no pre-selection capture, actual video or joint-level pose reconstruction. Normal gameplay has no reporter sampling.
- Reopened the supplied analysis ZIP and confirmed the original fpscam.xml lacks landMaxAccel and that maindict.xml has conditional Biomefx XML references. No new particle renderer fix in this batch. Ground and graphics condition selection and legacy NIF particle runtime remain open. Animal movement root cause, camera rotation/drag feel, food panel, missing audio coverage and outstanding visual defects remain unresolved.
- A separate Python numerical check reproduced the new wheel integral (0.16 at all four frame rates, float32) and sound-selection top-bit bucket coverage. This is not execution of Rust code. No cargo executable or GitHub network access from the local container; source changes committed through GitHub connector, no compiled tests or Windows build started. With 35 accumulated commits since first gameplay correction, prioritize a compile-validation checkpoint before accumulating many more unverified changes.

## Windows validation checkpoint

- Start the classic fast Windows x64 build and registered regression suite for the accumulated Test 7 changes. Runtime visual and gameplay verification remains pending.

## Post-validation follow-up (before next live playtest)

- Build 570da3d, run 48453568630: Windows package job succeeded, including registered classic regressions. Artifact openzt2-classic-windows-amd64 (16361261375) exists and is not expired at this check. Keep this build as the next runtime comparison baseline.
- 463c440: resolve a replacement audio clip before evicting an active voice from its pool; a missing clip must not interrupt existing playback. This handles an absent resolved clip, not asynchronous decoder failures or all missing audio sources.
- 89f51fa / ea5e3b5: suppress keyboard/mouse input when the primary game window is unfocused, and release cursor capture until focus returns. Controller input remains separately owned. bc23867 adds focus/capture regression; 51a33f9 registers it.
- 55641d3: separate UI activation history (512 entries, 60-second window) from general history (2048 entries) so frequent authored UI triggers cannot evict camera/audio/failure evidence. Extend bounded-history regression. State files retain both sections with relative timestamps.
- These additional commits have not been compiled or tested in Windows. Do not replace the validated baseline until a later build succeeds. Remaining live visual, animal movement, food panel, camera feel and Biomefx effect issues remain open.

## Post-validation follow-up — held overhead rotation and information presentation

- b5f8707 / 67cd114 / c9e4e03 / c810732: sample held digital rotation independently of per-frame mouse look and one-shot input messages. Overhead Q/E now applies while held, with remappable keyboard/controller bindings. Construction placement and non-freeform fence tools retain their rotation ownership; system-originated discrete requests remain supported. Other camera modes and mouse drag sensitivity are unchanged. c891e97 adds an ECS regression for holding, releasing and construction ownership; ae721f4 registers it.
- c1da647: nested prefab presentations now use the nearest explicit ancestor RenderLayers when hydrated. This addresses a concrete isolation mismatch for model attachments (e.g. sign state geometry) in the catalogue preview hierarchy. Existing default world rendering is unchanged where no explicit ancestor layer exists. Verify actual preview and world render results in the next build.
- f1b5b93: refresh the authored icon crop when selected-entity information visual nodes are reused, not only when their image component is created.
- 2d43fd0: refresh catalogue details when the active world definition registry or UI document assets change, even without a new selection. These two UI fixes address stale projection paths; they do not establish the specific cause of the blank food information panel.
- Ten further commits including this record, all source-only. The last successful Windows artifact remains 570da3d (run 48453568630). New regression and build checks pending. Repository search on the fork returned no results, so cross-crate call sites have not been exhaustively checked. Biomefx dictionary lowering, animal motion root cause, and drag sensitivity remain open.

## Autonomous work checkpoint — classic particle routing and motion evidence

Baseline: successful Windows build 570da3d, Actions run 48453568630 (do not discard this comparison artifact). GitHub compare confirms 30 additional commits on top of that baseline before this checkpoint, including 13 since d9c6a43.

Completed this batch:
- b6f52ec, c4e6523, dcebf90, 7c316aa, 34b656e, f809ffd, 09240f5: load the installed classic Biomefx dictionary at archive revision boundaries, select the authored XML wrapper by graphics and sampled terrain, resolve its model, hydrate labelled native NIF particle emitters with composed authored node transforms, and retire the world-owned effect using removeTime. Bounded five-second loading timeout and terminal asset failures retire the request. Classic one-shot runps and non-attached runpeff without special water-offset semantics use this path. Direct paths, other keys and attached/stopped effects retain their previous routing.
- Reopened the actual supplied analysis ZIP: high/med grassland resolves Dust (2.0 s); desert Sand, tundra Snow, and ground=water Splash (1.32 s). Low quality resolves an explicit empty rule. Python independently checked these dictionary/wrapper references. Specificity-first and water-preferred tie-breaking are compatibility decisions, not verified original engine precedence. High/low effects quality maps to corresponding authored conditions (med and high have equivalent original Biomefx rules). No original assets copied. Native particle visual/texture parity and the precise event form in the shipped binary animations are still unverified; the export does not include the NIF binaries.
- d30736a, a4e6fba: honor native particle emission start/stop windows using per-frame overlap and fractional spawn counts. Existing legacy presentation clock retained. Added boundary regression.
- 71325e8: register dictionary and emission-window regressions.
- ad060f3: retain 15-second, 10 Hz motion history of selected animal plus up to three candidates within 3 m of the forward pointer ray. Record species/variant IDs. Pointer candidates are approximate, not an occlusion-tested selection. No video or raw desktop recording. c40ff6a updates test instructions; prior selected-only build remains usable.
- 4f710d0: apply held rotation in first-person modes, respecting authored action permissions and retaining system discrete events.
- Local verification: actual XML checked, Rust compiler unavailable locally. No claim of runtime correctness. The current commit triggers classic fast Windows compile, regressions and packaging for the 30 accumulated changes. Inspect the run before treating any new artifact as usable.

Resume in this order after the compile checkpoint:
1. Inspect the new CI job and resolve any compile or regression failures, including held-axis callers, classic dictionary asset APIs, and added reporter queries. Preserve the prior successful artifact.
2. Investigate missing legacy particle texture/material binding and source coordinate conversion; compare existing authored PSYS texture path and legacy NIF source metadata. Avoid inventing particle colors or claiming Biomefx fully fixed before runtime tests. Extend dictionary routing only when actual original command forms and attachment/stop semantics are established.
3. Correct mouse drag displacement vs elapsed-time integration (mouse movement is already a per-frame displacement). Keep keyboard/controller rotation rates separate; test at 30/60/144/240 FPS and preserve authored UI/camera mode ownership.
4. Review animal root-motion/navigation/clip event timing and food-panel catalogue/definition resolution using exact source evidence. Do not change animal poses or AI blindly. New pointer-motion evidence should narrow reports 0014/15; actual movement verification requires the user's next playtest.
5. Recheck guest head/vendor attachment and texture/LOD corrections on Windows, then remaining sound coverage, signs, terrain/preview and report capture. Continue optional bounded diagnostics and asset validation after concrete gameplay defects. Video capture remains unimplemented.
6. If a runtime observation is required, keep the current checkpoint and report the exact test needed; otherwise continue source-backed improvements without asking for intermediate approval. At any execution boundary, record branch head, changes, tests, next steps and open blockers here.

## Autonomous work checkpoint — frame-rate-independent camera look and food list investigation

- Previous validation run 48468700334 (252dd12) was still in the Windows packaging step when checked; no artifact or conclusion yet. Preserve the confirmed 570da3d artifact. Do not launch competing builds while this validation is in progress.
- 80db7da / 14a68e9 / b6ea0ef / 7cd4dbd / 9a70913: accumulated mouse motion is already a displacement. Convert it to a rate using real frame time and a 60 Hz reference (retains prior small-motion sensitivity at 60 Hz). Remove the inappropriate bounded-stick clamp from mouse rate while keeping keyboard/controller turn bounded. Applies to overhead and first-person consumers; photo mode already integrates the rate directly. Actual original sensitivity and feel are not established.
- ddfefca / 44d87e0: register a regression using 1920/-960 pixels across 30/60/144/240 frames, with invalid input checks and first-person integration tests. Independent float32 numerical calculation passed with maximum error below 2e-6; Rust regression execution pending.
- Reopened report 0010 screenshot and original analysis ZIP. The empty panel is the grizzly bear keeper recommendation panel, not the purchase-details text panel. Original ui/layout/sort.xml declares ZTUIContextList name="Food Typelist Rec" kind="food" columns="4"; shell.xml uses ZTUITypeList name="Food Typelist" kind="food". FoodDish_Fish and other original food binders have purchase controls; the prior runtime log confirms at least Terrain_Bamboo was selected for placement. Parser/lowerer already recognizes ContextList and TypeList. This is not yet evidence that the keeper recommendation list receives the correct rows or species filtering.
- 0d149f3 / 35c4a90: don't acknowledge active catalogue revisions before the definition view is available in row-count and row-binding systems. c03f19c: report resolved food list row counts and node IDs at INFO, including zero. These fixes cover a readiness gap and improve diagnosis; they do not prove the blank keeper list fixed.
- 9ca5897 / 38080e3: NIF particle documents contain raw source Z-up vectors, while scene transforms use the converted Y-up basis. Convert gravity direction, point gravity position, plane normal and symmetric spawn extents in Hanabi preparation, with regression registration. Do not change source emission-angle interpretation, material/color/alpha semantics, or claim visual parity. Legacy particle texture support still requires renderer/asset-binding work.
- Twelve source/test commits before this checkpoint. No local Rust compiler; previous CI still running. Avoid starting overlapping CI; next validate these commits after run 48468700334 completes.
- Next: inspect that run's result and fix any compiler/test failures before further broad changes. Then build this batch, investigate native NIF particle texture binding (existing legacy renderer does not bind authored base texture), row template readiness and keeper context filtering, and animal locomotion/event timing. The original NIF binaries are not included in the analysis export. User need not provide new evidence until a usable test build is ready. At next live playtest specifically compare right-drag sensitivity, food tab in shell vs keeper recommendation panel, particle appearance and animal movement.

## Autonomous checkpoint — legacy particle textures and deferred UI row requests

- Confirmed Windows package run 48468700334 (252dd12) completed successfully; openzt2-classic-windows-amd64 artifact ID 16368012603 was present and not expired. Keep this as the latest validated build, with 570da3d as the earlier comparison. Successful CI is not gameplay validation.
- 081fc39: preserve authored initial particle size in the Hanabi grow/fade gradient (absolute size, not a multiplier). Handle zero and overlapping windows with sorted unique keys and a bounded minimum-envelope approximation. Continue using maximum authored lifetime for normalized keys; exact per-particle second-based timing is not implemented.
- 6e4857b / cd67a9f / 740f5d6 / b9fcd31 / 52374e9 / 3d02e13: carry optional archive-resolved NIF base texture in the legacy effect record; resolve the nearest inherited NiTexturingProperty/NiSourceTexture through the existing archive resolver; register the image dependency on the labeled asset; create a clamp-linear texture slot and modulate RGBA by the sampled image in a Hanabi render modifier; bind the corresponding image handle on each billboard instance. Existing texture-free and mesh-particle paths remain unchanged. Missing reference is logged without guessing an image. This does not reproduce native alpha test/blend modes, UV animation, mesh prototype materials, embedded texture images or all source sampler modes. The shader uses the existing wave-surface modifier API as the implementation reference. Original NIF binaries and a GPU runtime are not available for this pass; actual shader compilation, UV and visual parity require validation. Fork-wide code search returned no matches, so downstream struct literal/call-site coverage is not proven until CI.
- 808cab1: persist the last requested row count per live UI list while localization is unavailable instead of allowing messages to expire before projection. Retain the existing 256-row cap; discard pending requests for removed lists. Applies to all reusable lists including food context lists, but does not establish the cause of report 0010 or implement species-specific keeper recommendations.
- a464088: register the particle size and deferred list count unit-test filters. Tests added, not yet executed.
- Nine additional source/test commits verified by GitHub compare since 4099d69; 22 since successful 252dd12, excluding this checkpoint. This commit starts a fast Windows compile/regression/package checkpoint containing both the previous mouse/food/basis batch and this batch. No local Rust compilation.

Resume:
1. Check the new run, fix compile or regression failures (new optional field constructors, lower_all callers, Hanabi modifier and labeled asset API, row-system parameter). Keep previous successful artifacts available.
2. Review animal locomotion and animation timing using actual movement logic, without changing species-specific behavior blindly. The new selected/near-pointer telemetry still needs a live report.
3. Trace keeper ContextList row count and template resolution, species-aware food recommendations; compare actual shell and keeper logs. Do not claim the list fixed by generic readiness changes alone.
4. Check remaining audio source/trigger coverage and guest/vendor rendering in actual reports; refine native particle alpha/blend/UV support after examining real NIF references and shader results. Optional video capture and automated asset validation remain open.
5. When the new artifact is ready, prioritize the user's runtime verification of the accumulated visual and interaction fixes. Preserve checkpoints and distinguish code changes, CI success and live-confirmed fixes.
