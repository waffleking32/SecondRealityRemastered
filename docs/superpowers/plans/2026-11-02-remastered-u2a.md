# Remastered U2A Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add U2A, the ships over ALKU's still landscape, to the player, live and exported, at any
shape and refresh rate, in `smooth` and `classic` styles, on the demo's block-1 music cues. The
part has three stages: the still landscape (the hold), the Sippi and the three `s01` ships from the
VISU stream, and the bare landscape at the end.

**Architecture:**
- **Task 1 refactors U2E's engine into a shared crate `effects/visu`** (scene loader, replay,
  rotation helpers, pose interpolation behind a pose source, the integer pipeline, the CPU
  reference, the mesh builder, coplanar layers and the generic object pipelines with their WGSL).
  U2E keeps its own timeline, extended scene, scene table and palette, intro, world pass and
  fade, and its tests and goldens do not change.
- **The landscape is ALKU's shared crate `effects/landscape`** (package `landscape`, ALKU spec
  §4.2 and §4.9): the panorama at column offset 320, its page, smooth's canvas, the GPU side and
  the WGSL sampling module. U2A has no canvas of its own.
- A new effect crate, `effects/u2a`:
  - the embedded scene, the merged palette, and the landscape page from `landscape`;
  - `U2aPoses`, the stream's poses plus two lead-ins;
  - a `Timeline` that turns a tick into a `U2aState`;
  - one WGSL module for the landscape and the end overlay, over `landscape::WGSL` and around
    `visu::objects::ObjectPass`.
- `srr-music` gains `U2A_START` (with `skip`), and `bins/remastered` gains a registry entry.

The effect stays a pure function of `Time` and `Framing`. The replay runs once, in
`Timeline::new`.

**Tech Stack:** unchanged from the foundation (Rust 1.99, edition 2024, wgpu 30.0.1, bytemuck,
`sr-audio`/`sr-assets`/`sr-engine` at tag `v2026-10-31.0`). `sha2 =0.10.9` is already in
`[workspace.dependencies]`; `effects/u2a` uses it as a dev-dependency only. No new dependencies.

**Spec:** `docs/superpowers/specs/2026-11-02-remastered-u2a-design.md` (drafted in
`.superpowers/drafts/`). §3 holds every tick, §4 every rule, §4.8 the reuse of U2E, §5 the oracle
hashes. Read it with this plan, and read the U2E spec and plan for the modules Task 1 moves.

**Prerequisite:** the U2E and ALKU plans have been executed (`effects/u2e`, `effects/landscape`
and `effects/alku` exist and the gate passes). U2E's has; if ALKU's has not, stop and report.

**Reference implementation:** the faithful port at `/home/ew/workplace/reality/SecondRealityRust`:
- `bins/secondreality/src/parts/u2a.rs`;
- `parts/visu/{mod.rs,math.rs,draw.rs}` (`Ring`, `Variant::U2a`, `Driver::draw_frame`);
- `crates/sr-assets/src/visu.rs`.

The port is MIT-licensed and by the same author, so CPU-side code and unit tests may be adapted
from it. Note in each file which port file it comes from.

Where a test's expected value in this plan disagrees with what the port actually does, the port
wins. Fix the test, and say so in the commit message. Every value below was measured on 2026-11-02:

- from the port's release binary: `--block 1 --headless --no-audio --dump-frames 5956..=7510
  --positions …`, with frames numbered boot = 5956 + tick, and `--part u2a` for the gate it would
  have (6,586);
- from a Python decode of the stream and the objects, in the `sr_assets::visu` formats, and a
  float replay of the projection;
- from a Python replay of the port's `Ring` (`Variant::U2a`), which reproduces every measured page
  change from boot 7025 on.

## Global Constraints

- **Repo:** `/home/ew/workplace/reality/SecondRealityRemastered`, on branch `main`, remote
  `origin` (private). Push, merge and tag only with the user's explicit go-ahead.
- **Git dependencies:** `{ git = "https://github.com/waffleking32/SecondRealityRust", tag = "v2026-10-31.0" }`
  for `sr-audio`, `sr-assets` and `sr-engine`. Use HTTPS, so CI needs no SSH key.
- **Versions:** pin every direct dependency with `=x.y.z` in `[workspace.dependencies]`, and
  commit `Cargo.lock`.
- **Music:** `PlayerOptions { quality: Quality::Enhanced, ..Default::default() }`, 48,000 Hz,
  stereo, never altered.
- **Original tick rate:** `TICK_HZ = 70.086` (as `f64`). Cues stay integer ticks.
- **Never spin-wait.** Block on vsync, channels or condvars.
- **Building:** only one build at a time, because `target/` is shared. Do not create git
  worktrees.
- **Gate before each commit that touches code:**
  - `cargo test --workspace`: 0 failures, 0 warnings;
  - `cargo clippy --workspace --all-targets -- -D warnings`, and the same with `--release`.
- **Formatting:** run `cargo fmt`.
- **Commit trailer:** `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- **GPU tests** need an adapter.
  - On this host: Mesa Dozen on the RTX 3090. In CI: lavapipe.
  - When no adapter is found, a GPU test prints `skipped: no adapter` and returns. It fails for
    that reason only when `SRR_REQUIRE_GPU=1` is set, which CI sets.
- **Golden images:** PNGs under `tests/golden/`.
  - `SRR_BLESS=1` rewrites them.
  - A comparison passes when ≤ 0.5% of pixels differ by more than 3/255 in any channel.
- **Order with the other drafts:** this plan depends on U2E and on ALKU (`effects/landscape`). `assets::module` already serves
  `"MUSIC0"` after U2E's Task 6. The registry's unknown-part test is handled in Task 7: switch
  its current unregistered name (whatever earlier merges left) to `"panicend"`.

## Review Focus

1. **The refactor changes nothing in U2E.** Task 1 moves code; U2E's nine `.idx` hashes, three
   `.rgb` hashes and 24 goldens must pass with no expected value edited and no PNG re-blessed.
   Any behavioural change there is a bug in the move. Task 1.
2. **State numbering and the time map.** State s is the scene after s frames have been parsed.
   The port first displays state S at tick S + 1046; the remaster's continuous state is
   s = t − 1048. The oracle compares state s with the boot 5956 + S + 1046. An off-by-one fails the
   SHA test at state 23 or 504. Tasks 3 and 4.
3. **The merged palette and the clear.** The reference page is cleared with the landscape
   (`Clear::Picture`), not a byte; entries 192–255 are the picture's palette. Task 4.
4. **Lead-ins never blend toward a stale `r0`.** Before an instance's first on-state its `r0` in
   the replay is zero (the stream wrote nothing); the lead-in extrapolates from states a and a + 1
   only. Task 3.
5. **No outcode or window clip.** The ships draw outside rows 25–174 in 4:3 and 9:16. Only the
   GPU's clipping and the Z = 512 near plane cull. Tasks 5 and 6.
6. **Colour order.** Palette values are 6-bit display units, divided by 63 and decoded from sRGB;
   `landscape`'s canvas is built in linear light after that decode. Tasks 5 and 6.
8. **The hand-over.** U2A's landscape at tick 0 is ALKU's last frame in every shape and style:
   column offset 320, `centre` = 480, and the shared pixel rules `landscape_classic_at(u, v, 320)`,
   `landscape_view(u, v, 320.0, lod)` and `landscape::canvas_lod`, which ALKU's pass uses too.
   Tasks 5–7.
7. **Seeking and export determinism.** `Timeline::at` must not depend on earlier calls. Task 7.

---

### Task 1: extract `effects/visu` from `effects/u2e`

This task applies the U2E final review's hand-off (`.superpowers/drafts/rulings-pending.md`, the
"U2A hand-off" entry): a pose source instead of `&Extended` + `Set`, the fov per state, the mesh
and the object pass free of `Timeline`/`U2eState`, the generic object pass split from U2E's intro
and world passes, and U2E's scene table left in `u2e`. Names below are as they landed in
`effects/u2e/src`.

**Files:**
- Create: `effects/visu/Cargo.toml` (srr-core, srr-gpu, wgpu, bytemuck, anyhow, sr-assets; dev:
  sha2 only if a moved test needs it), `effects/visu/src/{lib.rs,scene.rs,replay.rs,rotation.rs,poses.rs,mesh.rs,coplanar.rs,reference.rs,objects.rs,visu.wgsl}`,
  `effects/visu/src/fixed/{mod.rs,math.rs,light.rs,order.rs}`
- Modify: `effects/u2e/Cargo.toml` (depend on `visu`), `effects/u2e/src/*` (the moved modules
  become `use visu::…`), `effects/u2e/src/u2e.wgsl` (keeps `vs_full`, `fs_intro_classic`,
  `fs_intro_smooth` and `fs_world` only; `vs_classic`, `fs_classic`, `vs_smooth` and `fs_smooth`
  move to `visu.wgsl`), `effects/u2e/src/pass.rs` (`U2ePass` keeps the intro, void and world
  passes and owns an `ObjectPass`), the root `Cargo.toml` (`visu = { path = "effects/visu" }` in
  `[workspace.dependencies]`)
- Test: the moved unit tests move with their modules; U2E's integration tests
  (`effects/u2e/tests/{effect,port_oracle,u2e_golden}.rs`) stay and change only their `use` lines

**Interfaces (spec §4.8):**
- `visu::scene::{Scene, InstanceInfo, NO_OBJECT}` with `Scene::load_from(name: &str, files: &[(&str, &[u8])]) -> anyhow::Result<Scene>`
  and `Scene::object`, moved as they are. **Stay in `u2e::scene`** (U2E-specific): `FILES`, `NAME`,
  `palette()` and a free `load() -> Result<Scene>` = `Scene::load_from(NAME, &FILES)` (today's
  `Scene::load`, which cannot stay an inherent method of a foreign type). `Scene::objects` stays
  `Vec<Rc<ObjectData>>`; switch to `Arc` only if a scene must be built off the render thread
  (nothing does: `Effect` is not `Send`).
- `visu::replay::{Mat, Replay}`: `Replay::new(&Scene)` as U2E's, minus the `frame.fov == FOV`
  assertion, plus `pub fov: Vec<u8>` **indexed by state** like `cam`, `r0` and `on` (state s keeps
  the fov of the last frame parsed into it; state 0 takes frame 0's). The fov steps at whole
  states and is never interpolated. `u2e::replay::FOV` (0x1c) stays, with a U2E test that
  `replay.fov` is `FOV` at every state.
- `visu::rotation`: U2E's `rotation` module, moved whole.
- `visu::poses`:
  - `Pose { pub m: [f64; 9], pub t: [f64; 3] }` with `from_mat`, `lerp`, `round` (moved from
    `u2e::extended`) and `CameraPose { pub r: [f64; 9], pub p: [f64; 3] }` with
    `camera_at(replay, s)` (moved from `u2e::timeline`);
  - `pub trait PoseSource { fn camera(&self, s: f64) -> CameraPose; fn camera_int(&self, n: u32) -> Mat; fn pose(&self, instance: usize, s: f64) -> Option<Pose>; fn pose_int(&self, instance: usize, n: u32) -> Option<Mat>; }`.
    `pose_int` is the `(instance, n) -> Option<r0>` that replaces `fixed::candidates`' `match set`,
    and `camera_int` replaces its `ext.replay().cam[n]`;
  - `Stream<'a>(pub &'a Replay)`: the stream's on set and poses (today's
    `Extended::stream_on`/`stream_pose`, i.e. `Set::Stream`), interpolated only where the instance
    is on at both neighbouring states;
  - `u2e::extended::Extended` implements `PoseSource` with its `pose`/`pose_int`. U2E keeps `Set`
    and `set_for` as its per-shape choice between `Stream(ext.replay())` and `ext`.
- `visu::fixed`: the moved `math`, `light`, `order`; `F_DEFAULT`, `ASPECT`, `DrawFace`,
  `DrawnInstance`;
  - `projection(fov: u8) -> Projection`: `window(0, 319, 25, 174, 512, 9_999_999)` with
    `camera_angle(u16::from(fov) << 8, ASPECT)` (replaces the constant `ANGLE`/`projection()`);
  - `DrawConfig { pub projection: Projection, pub hacks: OrderHacks }`,
    `DrawConfig::at(replay: &Replay, n: u32, hacks: OrderHacks) -> DrawConfig` (projection from
    `replay.fov[n]`), `OrderHacks::{None, U2e}`;
  - `draw_instances(scene: &Scene, poses: &dyn PoseSource, n: u32, cfg: &DrawConfig, outcodes: bool) -> Vec<DrawnInstance>`
    (outcodes against `cfg.projection`) and
    `draw_list(scene: &Scene, poses: &dyn PoseSource, n: u32, cfg: &DrawConfig) -> Vec<DrawFace>`.
  `OrderHacks::U2e` is U2E's `_` and `s01` hacks with currframe 2n; `None` is a plain stable
  descending sort.
- `visu::reference`: `CLEAR`, `Page`, `clip_and_fill`, `rgb` moved; `Clear::{Byte(u8), Picture(&[u8])}`;
  `frame(scene: &Scene, poses: &dyn PoseSource, n: u32, cfg: &DrawConfig, clear: Clear) -> Vec<u8>`,
  projecting and clipping with `cfg.projection`.
- `visu::mesh::{Vertex, LIGHT, shade, ramp_end, build}`:
  `build(scene: &Scene, poses: &dyn PoseSource, s: f64, n: u32, cfg: &DrawConfig, layers: &Layers) -> Vec<Vertex>`,
  the camera from `poses.camera(s)`. No `Timeline` or `U2eState`.
- `visu::coplanar::{Layers, layers}` unchanged.
- `visu::objects`, **the generic object pass only** (classic and smooth):
  - `ObjectUniforms { xform: [f32; 4], mul: [f32; 2], add: [f32; 2], size: [f32; 2], camera: [[f32; 4]; 3], add6: f32 }`
    — the object half of today's `U2ePass` params block, with `mul`/`add` taken from
    `cfg.projection` (+ `delta`) instead of `fixed::projection()`, the camera rows from a
    `CameraPose` instead of `U2eState`, and smooth's 6-bit add (U2E's `fade`) as a field;
  - `ObjectPass::new(gpu: &Gpu) -> ObjectPass`, `set_palette(&self, gpu: &Gpu, pal: &[[u8; 3]; 256])`
    (today's `upload_palette`; U2E calls it with its main palette or `fade_dac(n)`),
    `draw(&mut self, gpu: &Gpu, enc: &mut wgpu::CommandEncoder, target: &Target, verts: &[Vertex], u: &ObjectUniforms, style: Style)`;
    it never clears: smooth loads colour and depth into `msaa_view` (or `view` with 1 sample) and
    resolves; classic attaches **no depth** and draws into the 1-sample `view` (`Target`'s depth
    view has 4 samples: attaching it would be a validation error);
  - `view_transform(frame: &Framing) -> [f32; 4]`, `ORIGINAL_GRID: [f32; 4]` and `DELTA`, moved;
    they take (u, v) in square units, v = 1.2·(row − 25).
- `u2e::pass::U2ePass` keeps the intro pipelines, the void clear (`void_colour(fade)`) and the world
  pipeline in `u2e.wgsl`, and owns an `ObjectPass`. Today smooth draws world then objects in one
  render pass (`draw_smooth`); after the split the world pass clears and **stores** the MSAA colour
  and depth and the object pass loads them and resolves. The goldens must not move.
- **U2E keeps thin wrappers with its old signatures** so its tests change only their `use` lines:
  `reference::frame(scene, ext, n)` = visu's with `Stream(ext.replay())`, `Clear::Byte(CLEAR)` and
  `DrawConfig::at(replay, n, OrderHacks::U2e)`; `mesh::build(tl, state, set)`;
  `fixed::draw_instances(scene, ext, n, set, outcodes)` and `fixed::draw_list(scene, ext, n, set)`;
  `fixed::projection()` = `visu::fixed::projection(FOV)`; `extended::pose_int`.

- [ ] **Step 1:** Record the baseline: run `cargo test -p u2e` and note the pass count. Run
  `git status --short tests/golden` (clean).
- [ ] **Step 2: Move** the modules listed above with `git mv` where a file moves whole, then
  generalise the seams (the file table, the fov per state, the pose source, the clear, the
  projection and camera uniforms, the object pass split). Write no new behaviour.
- [ ] **Step 3: Add the new unit tests**: in `visu::poses`,
  `stream_poses_skip_instances_that_are_off` (a two-instance toy replay: `pose` is `None` where
  off, and never blends with a state where the instance is off); in `u2e`, the fov assertion moved
  out of `Replay::new` (`replay.fov` is `0x1c` at every state).
- [ ] **Step 4:** Run `cargo test -p visu -p u2e`. Expected: the u2e + visu pass count equals
  Step 1's baseline + 2, all passing; `git status --short tests/golden` still clean. Then the
  gate.
- [ ] **Step 5: Commit:** "visu: the VISU engine as a shared crate, moved out of u2e unchanged".

### Task 2: `U2A_START` and the music anchors

**Files:**
- Modify: `crates/srr-music/src/song.rs`, `crates/srr-music/src/lib.rs`
- Test: unit tests in `song.rs` (U2E's Task 1 already added `const MUSIC0`)

**Interfaces:**
- `pub const U2A_START: Start = Start { song: "MUSIC0", order: 0, skip: 5556, pre_roll: 0, tick_offset: <found> }`,
  re-exported from `srr_music`. Its comment states:
  - order 0 is block 1's start (`music_for_part("u2a")`, `MAIN/U2.ASM:766-786`);
  - U2A's tick 0 is block-1 boot 5956, and block 1's clock starts at frame 400, so 5,556 polls are
    skipped silently (as TUNNELI does, ruling T2);
  - `tick_offset` was found by search against the port's `--block 1` per-tick CSV (spec §3.2);
  - the port's `--part u2a` run is not used: its gate would open at tick 6,586 (ruling UA1).

- [ ] **Step 1: Write the failing tests:**

```rust
// The port's `--block 1 --headless --positions` run (measured 2026-11-02), boot − 5956: the
// published position at these effect ticks; the entries marked first are a row's first tick.
const U2A_ANCHORS: [(i64, (u8, u8)); 12] = [
    (0, (9, 57)), (5, (9, 57)), (6, (9, 58)), (618, (10, 63)), (619, (11, 0)),
    (1029, (11, 46)), (1030, (11, 47)), (1178, (11, 63)), (1179, (12, 0)),
    (1546, (12, 41)), (1547, (12, 42)), (1551, (12, 42)),
];
#[test] fn u2a_effect_ticks_publish_the_demos_positions() {
    let mut m = Music::new(MUSIC0, &U2A_START).unwrap();
    for (tick, pos) in U2A_ANCHORS {
        while m.effect_tick() < tick { m.poll(); }
        assert_eq!(m.position(), pos, "at effect tick {tick}");
    }
}
#[test] fn the_u2a_gate_opens_on_tick_1030() {
    let mut m = Music::new(MUSIC0, &U2A_START).unwrap();
    while m.effect_tick() < 1030 {
        let (order, row) = m.position();
        assert!(!(order > 10 && row > 46), "early gate at {}", m.effect_tick());
        m.poll();
    }
    assert_eq!(m.position(), (11, 47));
}
#[test] fn the_u2a_skip_is_silent() {
    let mut m = Music::new(MUSIC0, &U2A_START).unwrap();
    assert_eq!(m.polls(), 0);
    let mut out = Vec::new();
    m.drain(&mut out);
    assert!(out.is_empty());
}
```

- [ ] **Step 2:** Run `cargo test -p srr-music u2a`. Expected: FAIL to compile.
- [ ] **Step 3: Implement**, then find `tick_offset`: keep `skip` at 5556 and try 0 to 20; take the
  value for which every anchor matches. Expect 1. If no value fits, stop and report. Do not loosen
  the test or move `skip` without reporting.
- [ ] **Step 4:** Run `cargo test -p srr-music`, then the gate. Expected: all pass.
- [ ] **Step 5: Commit:** "srr-music: U2A start, block 1's MUSIC0 skipped to the part, pinned to
  the demo's rows".

### Task 3: `effects/u2a`, the scene, the palette, the poses and the timeline

**Files:**
- Create the assets: `assets/VISU/C/SCENE/U2A.00M`, `U2A.0AA`, `U2A.0AB`, `U2A.001`–`U2A.003` and
  `assets/VISU/C/U2ABG.UH` (7 files, 100,313 bytes), byte for byte from the port's `assets/VISU/C/`.
  `U2ABG.UH` is a test asset only (it pins `background()`); the landscape is drawn from
  `landscape::Panorama`.
  Add their rows to `assets/PROVENANCE.md` with the SHA-256s of spec §2.
- Create: `effects/u2a/Cargo.toml` (srr-core, srr-gpu, visu, landscape, wgpu, bytemuck, anyhow,
  sr-assets; dev: sha2), `effects/u2a/src/{lib.rs,scene.rs,poses.rs,timeline.rs}`
- Modify: the root `Cargo.toml` (`u2a = { path = "effects/u2a" }`)
- Test: unit tests in each module

**Interfaces:**
- `scene::FILES: [(&str, &[u8]); 6]` (`include_bytes!`); `scene::load() -> anyhow::Result<visu::scene::Scene>`
  (`Scene::load_from("U2A", &FILES)`).
- `scene::palette() -> [[u8; 3]; 256]`: `U2A.00M`'s 0–191, then the picture's 0–63 at 192–255
  (`U2A.C:152`), taken from `landscape::Panorama::decode().expect("HOI.U decodes").palette` (equal to `U2ABG.UH`'s; a test
  checks it).
- `scene::background() -> Vec<u8>`: 64,000 indices,
  `landscape::panorama::page(&Panorama::decode().expect("HOI.U decodes"), 320)`.
- `scene::{BAND_TOP: usize = 25, BAND_BOTTOM: usize = 174, COLUMN: usize = 320, CENTRE: f32 = 480.0}`
  (the panorama column offset and `landscape_smooth`'s `centre`, 160 + 320). The fov is the
  replay's (`DrawConfig::at`), 0x22 at every state.
- `poses::U2aPoses<'a>` implements `visu::poses::PoseSource`:
  - `camera`/`camera_int`: the replay's camera at state 1, for every s and n;
  - inside an on span: `visu::poses::Stream`'s pose;
  - before the first on-state a, for s ≥ b: the lead-in `r0(a) + (a − s)·(r0(a) − r0(a + 1))`
    (float; `pose_int` rounds it); `None` before b and wherever the stream has the instance off
    after a;
  - `U2aPoses::lead_in(instance) -> Option<(u32, u32)>` returns (b, a): computed at construction
    as the latest whole state b < a with no vertex at Z ≥ 512 (float pipeline), `None` when b = a.
- `timeline::{STATE_ZERO: f64 = 1048.0, TEARDOWN: i64 = 1551, FADE_OUT: f64 = 1535.0, DURATION_TICKS: f64 = 1552.0}`.
- `timeline::Phase { Hold, Flight, Done }`.
- `timeline::U2aState { phase, s: f64, whole: u32, overlay: f32, style: Style }`.
- `timeline::Timeline::new() -> Timeline` (loads the scene and runs the replay once; owns the
  `U2aPoses`) and `Timeline::at(&self, ticks: f64, style: Style) -> U2aState` per spec §4.4 and
  §4.6 (`overlay` = clamp((t − 1535)/16, 0, 1) in smooth, 0 in classic).

- [ ] **Step 1: Write the failing tests:**
  - `the_scene_is_u2a`: `instances.len() == 6`; objects `[1, 2, 3, 1, 1]`; 3 distinct objects with
    489 vertices and 219 faces; names `"s01"`, `"Sippi"`, `"moottori"` (quotes included); city 0;
    522 frames, the last `end`; `replay.fov` is `0x22` at every state (all 521 drawable frames).
  - `background_is_u2abg`: `background()` equals `sr_assets::load_any(U2ABG_UH)`'s decoded
    320 × 200 pixels, all 64,000, and `U2ABG.UH`'s palette equals `Panorama::decode().unwrap().palette`.
  - `the_palette_is_merged`: entries 191 = (53, 0, 0), 192 = (0, 0, 0), 193 = (10, 10, 10),
    195 = (63, 63, 63), 239 = (0, 0, 3), 255 = (0, 63, 0); `background()`'s indices are exactly
    {0} ∪ {192..=242}; rows 0–24 and 175–179 are all 192, rows 180–199 all 0, rows 25–174 contain
    no 0, and 192 only at (48, 113).
  - `the_stream_has_the_measured_spans`: instance 2 on [17, 521]; 1 on [260, 514]; 4 on
    [260, 519]; 5 on [271, 517] and [521, 521]; 3 never; the camera at state 1 equals the camera at
    state 521, with `m == [-16385, 0, 0, 0, 10, -16384, 0, -16384, -10]` and translation
    (−221, −323, 7088).
  - `the_lead_ins_start_behind_the_camera`: `lead_in(2) == Some((2, 17))`,
    `lead_in(1) == Some((253, 260))`, `lead_in(4)` and `lead_in(5)` are `None`; at b no vertex
    has Z ≥ 512, at b + 1 at least one has (instances 1 and 2);
    `pose(2, 17.0)` equals the replay's r0 at 17; `pose(2, 1.9)` is `None`; `pose(4, 259.0)` is
    `None`.
  - `the_timeline_follows_the_ports_ticks`: `at(1047.9)` is Hold; `at(1048.0)` is Flight with
    `s == 0.0`; `at(1343.0).s == 295.0`; `at(1550.5).s == 502.5`; classic `at(1343.7).whole == 295`;
    `at(1551.0)` is Done; smooth `overlay` at 1535, 1543 and 1551 is 0, 0.5 and 1; classic
    `overlay` is 0 everywhere; `at(5000.0) == at(1551.0)` in both styles.
- [ ] **Step 2:** Run `cargo test -p u2a`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.** Copy the assets and update PROVENANCE.md.
- [ ] **Step 4:** Run the tests and the gate. Expected: pass.
- [ ] **Step 5: Commit:** "u2a: the scene, the merged palette, the lead-ins and the timeline".
  (`U2ABG_UH` is `include_bytes!` in the test module only.)

### Task 4: the exact port oracle

**Files:**
- Create: `effects/u2a/tests/port_oracle.rs`

**Interfaces:** none new: `visu::reference::frame(&scene, &Stream(&replay), s, &DrawConfig::at(&replay, s, OrderHacks::None), Clear::Picture(&background()))`
and `visu::reference::rgb`.

- [ ] **Step 1: Write the failing test** `the_reference_matches_the_ports_frames`: for each row of
  spec §5's table (states 0, 23, 44, 99, 152, 204, 262, 297, 350, 402, 451, 504),
  `sha256(frame(…, s))` equals the listed `.idx` hash. Also
  `sha256(rgb(&frame(…, 0), &palette())) == "0a68ffb92f0e208a3eb34ace29fa1ea91a51bebfea3ec2733ca30cd5d8b5bbd6"`.
  State 0 is drawn with the replay's fov too (0x22): nothing is on, so the page is the picture.
- [ ] **Step 2:** Run `cargo test -p u2a --test port_oracle`. Expected: FAIL only if Task 1's
  generalisation of the clear or the fov is wrong (the engine itself is U2E's, already exact).
- [ ] **Step 3: Fix** until it passes. If a hash fails, diff the page against the port's dump.
  Regenerate it with `secondreality --block 1 --headless --no-audio --dump-frames <5956 + S + 1046>
  --dump-dir <scratch>`. Do not change the expected hash. The port is the oracle.
- [ ] **Step 4:** Run the tests and the gate. Expected: pass.
- [ ] **Step 5: Commit:** "u2a: the VISU reference reproduces the port's U2A frames exactly".

### Task 5: the landscape pass and classic

**Files:**
- Create: `effects/u2a/src/{pass.rs,u2a.wgsl}`
- Test: `effects/u2a/tests/u2a_golden.rs` (the classic half), plus `tests/golden/u2a-*-classic-*.png`

**Interfaces:**
- `pass::U2aPass` with `fn new(gpu: &Gpu, tl: &Timeline) -> U2aPass` (binds
  `let p = Panorama::decode().expect("HOI.U decodes");`, then builds
  `landscape::gpu::LandscapeGpu::new(gpu, &p, &landscape::canvas::build(&p))`
  once, which uploads the index panorama, its palette and smooth's canvas; creates the landscape
  pipelines with a layout whose group 0 is U2A's uniforms and whose group
  `landscape::gpu::LANDSCAPE_GROUP` (1, hard-coded in `landscape::WGSL`) is
  `LandscapeGpu::layout()`; and creates an `ObjectPass` with the merged palette) and
  `fn draw(&mut self, gpu: &Gpu, enc: &mut wgpu::CommandEncoder, target: &Target, tl: &Timeline, state: &U2aState, xform: [f32; 4])`.
- `pass::FULL_GRID: [f32; 4]`: maps u ∈ [0, 320) and v ∈ [−30, 210) (the whole 320 × 200 screen)
  onto a 320 × 200 target, one target pixel per original pixel.
- `u2a.wgsl`, compiled as `srgb::with_wgsl(landscape::WGSL + u2a.wgsl)`; its own bindings at
  group 0. `fs_landscape_classic`: reference (u, v) from the pixel through the inverse of `xform`
  (`landscape::band_transform`, equal to `visu::objects::view_transform`), then
  `landscape_classic_at(u, v, 320)`: the index at ⌊u⌋ + 320 (clamped to 0–639) and ⌊v/1.2⌋,
  both floors nudged off cell ties by `LANDSCAPE_TIE_BIAS`, `LANDSCAPE_BLACK` off the band, as
  ALKU's classic; `landscape_palette(index) / 63`, decoded. The draw sets `LandscapeGpu::bind_group()` at
  `LANDSCAPE_GROUP`.
- Classic per frame: the landscape into `target.view` (clear unneeded: full screen), then, in
  Flight, `ObjectPass::draw` with `visu::mesh::build(scene, &poses, s, whole, &cfg, &layers)`,
  `cfg = DrawConfig::at(replay, whole, OrderHacks::None)` (fov 0x22 at every state), and
  `ObjectUniforms` with `mul = (360, 316)` and `add = (159, 99)` from `cfg.projection`,
  `add6 = 0`.

- [ ] **Step 1: Write the failing tests:**
  - `classic_matches_the_reference_on_the_original_grid`: for the twelve oracle states, render
    classic at whole state s through `ORIGINAL_GRID` into a 320 × 150 target. Compare each pixel
    with `pal[reference[(row + 25)·320 + x]]`, decoded and encoded to 8 bits, within 3/255:
    - with a test-only `Stream` pose source, at most 2% may differ;
    Record the measured share in a comment. If it exceeds 2%, stop and report.
  - `the_lead_ins_stay_out_of_the_band`: whole states 10 and 257 through `ORIGINAL_GRID`,
    `U2aPoses` against `Stream`: at most 0.5% of pixels differ (record the shares).
  - `the_classic_hold_is_the_ports_frame`: tick 500 through `FULL_GRID` at 320 × 200 equals the
    hold `.rgb` (regenerate it from `reference::rgb(&background(), &palette())`, whose hash Task 4
    pins) within 1/255 in every pixel.
  - Goldens, classic: ticks 500, 1100, 1250, 1320, 1400 and 1545 at 320×180 and 180×320, through
    `golden::check("u2a-{tick}-classic-{w}x{h}", …)`.
  - Golden-free:
    - `the_classic_end_is_the_hold`: ticks 1551 and 3000 equal tick 500, at 320×180 and 180×320;
    - `classic_portrait_keeps_the_black_margins`: 180×320 tick 500, the rows above and below the
      band are pure black;
    - `classic_wide_shows_the_panoramas_columns`: 420×180 tick 500, the 50 columns left of the
      band are not all equal (the panorama's real columns 270–319, not a repeated column 0);
    - `classic_cuts_the_last_ships`: 320×180 tick 1550.5 differs from tick 500 in at least 5
      pixels.
- [ ] **Step 2:** Run `cargo test -p u2a --test u2a_golden`. Expected: FAIL to compile.
- [ ] **Step 3: Implement**, then run once with `SRR_BLESS=1` and **look at every blessed PNG**
  (Read the image files):
  - 500: the night landscape, stars, the hills and the rocks at the right;
  - 1100: the Sippi's grey underside across the top of the sky, with its lighter panels;
  - 1250: the Sippi smaller, receding above the hills;
  - 1320: three blue ships near the camera, the Sippi small behind them;
  - 1400: the ships banking toward the centre;
  - 1545: a few specks near the centre.
  The portrait images show the same scenes in the band, black above and below, with the Sippi or a
  ship overhanging the band where it does. Compare each by eye with the port's frame at boot
  5956 + tick: `secondreality --block 1 --headless --no-audio --dump-frames
  6456,7056,7206,7276,7356,7501 --dump-dir <scratch>` writes 320×200 `.rgb`; convert to PNG. Only
  then commit them.
- [ ] **Step 4:** Run without `SRR_BLESS`, then the gate. Expected: pass.
- [ ] **Step 5: Commit:** "u2a: the landscape and classic's painter pass, matched to the
  reference".

### Task 6: smooth: the landscape, the objects and the end overlay

**Files:**
- Modify: `effects/u2a/src/{pass.rs,u2a.wgsl}`
- Test: the smooth half of `effects/u2a/tests/u2a_golden.rs`, plus `tests/golden/u2a-*-smooth-*.png`

There is no `effects/u2a/src/canvas.rs`: smooth's canvas is `landscape::canvas` (built once,
uploaded by `LandscapeGpu` in Task 5), and its tests (the star statistics, the band, the ground,
the mirroring) live in `effects/landscape` (ALKU's Task 2). Do not re-add them here.

**Interfaces:**
- `fs_landscape_smooth`: reference (u, v) as classic's, then
  `landscape_view(u, v, 320.0, lod)`, which is `landscape_smooth(u + 320, v/1.2, lod, 480)`
  (ruling AK-M2: `centre` is the panorama column at the view's centre, 160 + 320), with `lod`
  from `landscape::canvas_lod(xform, width)` in a uniform (log2 of canvas texels per output
  pixel, at least 0), as ALKU's pass. It returns linear RGB. Above the band
  that is the whole panorama's star field; below it, the painted ice continued toward the viewer
  in perspective; past column 639 the canvas mirrors (position X shows 1280 − X).
- Smooth per frame:
  1. `fs_landscape_smooth` into `msaa_view` (or `view` with 1 sample), clearing depth to 0 and
     writing depth 0, and storing both for the object pass;
  2. in Flight, `ObjectPass::draw` in smooth style (U2E's depth, MSAA, lighting, ramps);
  3. while `overlay > 0` and in Flight, `fs_landscape_smooth` again with blend
     `src·overlay + dst·(1 − overlay)` (constant blend factor) and no depth test.
  Reference (u, v) is panorama position (u + 320, v/1.2): page row Y (v = 1.2(Y − 25)) is band
  row Y − 25 (`landscape_smooth` adds `EXTEND` itself). Document the mapping in `pass.rs`.

- [ ] **Step 1: Write the failing tests:**
  - Goldens, smooth: the same six ticks at both shapes, `u2a-{tick}-smooth-{w}x{h}`.
  - Golden-free:
    - `smooth_ends_on_the_landscape`: ticks 1551 and 3000 equal tick 500, both shapes;
    - `smooth_portrait_extends_sky_and_ground`: 180×320 tick 500, no pure black pixel in the top
      and bottom fifths, and at least one pixel with a channel ≥ 100/255 in the top fifth;
    - `the_sippi_slides_in_above_the_band`: 180×320 tick 1060 differs from tick 500 in the top
      fifth; at 320×180 tick 1060 differs from tick 500 in at most 1% of pixels, both styles
      (record the measured shares);
    - `smooth_fades_the_last_ships`: 320×180 tick 1550.9 differs from tick 500 in at most 0.5% of
      pixels.
- [ ] **Step 2:** Run. Expected: FAIL.
- [ ] **Step 3: Implement.** Bless and **look at every PNG**:
  - the same scenes as classic, with soft-filtered landscape, smooth Gouraud on the ships and
    antialiased edges;
  - in portrait, a continuous starry sky above the band with no streaks, and the ice continuing
    toward the viewer below with no visible seam at row 174 (as ALKU's portrait goldens);
  - at 1545, the specks visibly fainter than classic's.
- [ ] **Step 4:** Run without `SRR_BLESS`, then the gate. Expected: pass.
- [ ] **Step 5: Commit:** "u2a: smooth's shared landscape, depth-shaded ships and the end fade".

### Task 7: the `U2a` effect and the registry entry

**Files:**
- Create: `effects/u2a/src/effect.rs`
- Modify: `effects/u2a/src/lib.rs`, `effects/u2a/Cargo.toml` (dev: `alku`),
  `bins/remastered/Cargo.toml` (add `u2a.workspace = true`), `bins/remastered/src/registry.rs`
- Test: `effects/u2a/tests/effect.rs`; the unit tests in `registry.rs`

**Interfaces:**
- `u2a::U2a`, with `fn new(style: Style) -> U2a` and `impl Effect<Gpu>`:
  - `duration() = Time::from_ticks(1552.0)` and `name() = "u2a"`;
  - `prepare` builds the `Timeline` and the `U2aPass`, once;
  - `render` records and submits its own encoder, works with a target of any sample count, and
    uses `visu::objects::view_transform(frame)`.
- An `EffectEntry` in `registry::EFFECTS` after U2E's: `name: "u2a"`,
  `title: "U2A - ships over the landscape"`, `music: srr_music::U2A_START`,
  `make: |style| Box::new(u2a::U2a::new(style))`.

- [ ] **Step 1: Write the failing tests:**
  - `the_effect_is_u2a_and_lasts_1552_ticks`;
  - `rendering_is_a_pure_function_of_time`: with a 4-sample target at 320×180, tick 1400 rendered
    cold equals tick 1400 rendered after ticks 0, 1100 and 1300, in both styles; the same at
    180×320;
  - `after_the_end_the_last_frame_holds`: ticks 1551.5, 1552 and 3000 give equal frames;
  - export determinism: two `SRR_EXPORT_LIMIT` exports over a lead-in range (ticks 1050–1080, via
    the exporter's job with a start offset, or `render` of those ticks through two fresh effects)
    give byte-identical frames; the whole-part 4K export stays a hand check (Step 4);
  - `the_effect_draws_the_pass_goldens`: tick 1320 through `Effect::render`, both styles, 320×180,
    matches `u2a-1320-{style}-320x180`;
  - `the_handover_is_seamless` (`alku` as a dev-dependency): `alku::Alku` at tick 5551 equals
    `U2a` at tick 0, at 320×180, 180×320 and 420×180, in both styles, within the golden tolerance
    (≤ 0.5% of pixels differ by more than 3/255). If it fails, compare the (u, v) mapping and check
    that both parts call `landscape_classic_at`, `landscape_view` and `canvas_lod` (no local copy
    of the tie bias, `lod` or `centre`) before anything else;
  - in `registry.rs`:
    - `u2a_starts_in_block_ones_music0`: `find("u2a")` has `music.song == "MUSIC0"`,
      `order == 0`, `skip == 5556` and `pre_roll == 0`;
    - the unknown-part test: switch its current unregistered name (whatever earlier merges left,
      `"u2a"` after U2E's Task 6) to `"panicend"`.
- [ ] **Step 2:** Run `cargo test -p u2a --test effect` and `cargo test -p remastered`. Expected:
  FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** Run the tests and the gate. Then, by hand:
  - `cargo run --release -p remastered -- --part u2a`, then again with `--aspect 9:16` and with
    `--style classic`: a window should play the part with its music;
  - `SRR_EXPORT_LIMIT=20 cargo run --release -p remastered -- --part u2a --export out/u2a.mp4 --size 3840x2160 --fps 120`,
    and a 2160x3840 one. Extract and read frames near 15.7 s (the Sippi) and 19.5 s (the ships)
    from each with ffmpeg.
  - These should be seen and heard on their cues: the music's gate row and the Sippi's arrival
    (14.70–15.25 s), the first two ships (18.66 s) and the third (18.85 s), the bare landscape
    (22.13 s). Smoothness at 120 Hz is
    checked by the user on a native desktop; note that in the report.
- [ ] **Step 5: Commit:** "u2a: the U2a effect and its registry entry".

### Task 8: the README

**Files:**
- Modify: `README.md`

- [ ] **Step 1:** Add U2A (the ships over the landscape) to the opening list of effects, and `u2a`
  to the `--part` names. Mention that the VISU engine (`effects/visu`) is shared by U2E and U2A,
  and the landscape (`effects/landscape`) by ALKU and U2A.
- [ ] **Step 2:** Check that every name in `registry::EFFECTS` appears in the README's `--part`
  list.
- [ ] **Step 3: Commit:** "README lists U2A".
