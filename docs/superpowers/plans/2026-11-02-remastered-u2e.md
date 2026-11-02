# Remastered U2E Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add U2E, the city flight, to the player, live and exported, at any shape and refresh
rate, in `smooth` and `classic` styles, on the original's music cues. The part has four stages:
the white column and band, the flight through the VISU city from the 3D Studio stream, the logo,
and the fade to white.

**Architecture:** A new effect crate, `effects/u2e`:
- CPU data modules:
  - the embedded scene, loaded with `sr_assets::visu`;
  - a one-time replay of the animation stream;
  - the extended scene (statics, held instances, bridged vehicles);
  - `fixed`, a bit-exact transliteration of the port's VISU integer pipeline;
  - `reference`, a CPU transliteration of the port's polygon filler, the exact oracle;
  - a `Timeline` that turns a tick into a `U2eState`.
- One WGSL module with three passes:
  - the intro (full screen);
  - smooth's world (sky and road, full screen);
  - the objects (classic: painter's order, 1 sample; smooth: reversed-Z, 4× MSAA).
- `srr-music` gains `U2E_START`, and `bins/remastered` gains a registry entry.

The effect stays a pure function of `Time` and `Framing`. The replay runs once, in
`Timeline::new`.

**Tech Stack:** unchanged from the foundation (Rust 1.99, edition 2024, wgpu 30.0.1, bytemuck,
`sr-audio`/`sr-assets`/`sr-engine` at tag `v2026-10-31.0`). `sha2 =0.10.9` is already in
`[workspace.dependencies]`; `effects/u2e` uses it as a dev-dependency only. No new dependencies.

**Spec:** `docs/superpowers/specs/2026-11-02-remastered-u2e-design.md` (drafted in
`.superpowers/drafts/`). §3 holds every tick, §4 every rule, §5 the oracle hashes. Read it with
this plan.

**Reference implementation:** the faithful port at `/home/ew/workplace/reality/SecondRealityRust`:
- `bins/secondreality/src/parts/u2e.rs`;
- `parts/visu/{mod.rs,math.rs,draw.rs}`;
- `crates/sr-assets/src/visu.rs`.

The port is MIT-licensed and by the same author, so CPU-side code and unit tests may be adapted
from it. Note in each file which port file it comes from.

Where a test's expected value in this plan disagrees with what the port actually does, the port
wins. Fix the test, and say so in the commit message. Every value below was measured on 2026-11-02:

- from the port's release binary: `--part u2e` and `--block 3`, `--headless --no-audio
  --dump-frames … --positions …`, with frames numbered boot = 418 + tick;
- from a Python decode of the stream and the objects, in the `sr_assets::visu` formats;
- from a Python replay of the port's `Ring`, which reproduces the measured page changes.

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
- **Order with the other drafts (DDSTARS, LNS&ZOOM, MINVBALL, 3DSINFLD):** this plan depends on
  none of them.
  - If `assets::module` already serves `"MUSIC0"` when Task 6 runs, reuse it; otherwise add it.
    `assets/MAIN/MUSIC0.S3M` is already in the repo.
  - The registry's unknown-part test is handled in Task 6.

## Review Focus

1. **Bit-exactness of `fixed` and `reference`.** They are transliterations. Keep the original's
   three multiply paths apart:
   - `apply_matrix`: 32-bit wrapping products, then `>> 14`;
   - `rotate_vertices` and `single_z`: 64-bit products with `shrd`, matrix entries read as `i16`
     in `rotate_vertices` but as `i32` in `single_z`;
   - `rotate_normals`: 32-bit, truncated to `i16`.
   Also keep the filler's 0x8000 bias and its right-exclusive spans. The nine SHA tests of
   Task 3 fail on any slip. Tasks 3 and 4.
2. **State numbering.** State s is the scene after s frames have been parsed. It shows at tick
   280 + 2s, for s = 1..=1801. The name hack's currframe at the draw is 2s, so the window is
   901..=1099. A Python index k of frames is state k + 1. An off-by-one fails the oracle at state
   1000 or 1801. Tasks 2 and 3.
3. **Interpolating across toggles.** Never blend an instance's pose between a state where it is
   off (its `r0` is stale) and one where it is on. Bridges are the only fill, and they use the
   bounding on-span poses. Task 2.
4. **Painter's order on the GPU.** Classic issues all faces in one draw call, in order, with no
   depth attachment. The submission order is the visibility. Any sort or split by material breaks
   it. Task 4.
5. **No outcode culls against the original window.** In 4:3 and 9:16, objects above or below the
   original window must still draw. Only the GPU's clipping and the Z = 512 near plane cull.
   Tasks 4 and 5.
6. **Colour order.** Palette values, ramp interpolation and the fade's `+4n` are formed in 6-bit
   display units (clamped at 63), then divided by 63 and decoded from sRGB. Tasks 4 and 5.
7. **Seeking and export determinism.** `Timeline::at` must not depend on earlier calls. Rendering
   tick 3000 cold equals rendering it after ticks 0..3000. Task 6.

---

### Task 1: `U2E_START` and the music anchors

**Files:**
- Modify: `crates/srr-music/src/song.rs`, `crates/srr-music/src/lib.rs`
- Test: unit tests in `song.rs` (`const MUSIC0: &[u8] = include_bytes!("../../../assets/MAIN/MUSIC0.S3M");`
  unless another plan already added it)

**Interfaces:**
- Produces `pub const U2E_START: Start = Start { song: "MUSIC0", order: 18, skip: 0, pre_roll: 10, tick_offset: <found> }`,
  re-exported from `srr_music`.
- Its comment states:
  - order 18 is the port's `music_for_part("u2e")`;
  - the 10 pre-polls are `MusicStart::for_part("u2e", Some(418))` (the clock starts at 408);
  - `tick_offset` was found by search against the port's per-tick CSV (spec §3.2);
  - no `skip`: this is the demo's own `SECOND 4` run exactly (`--block 4`). Mid-chain runs land
    14 ticks later, which ruling U1 accepts.

- [ ] **Step 1: Write the failing tests:**

```rust
// The port's `--part u2e --headless --positions` run (measured 2026-11-02), boot − 418: the
// published position at these effect ticks; the entries marked first are a row's first tick.
const U2E_ANCHORS: [(i64, (u8, u8)); 13] = [
    (7, (0, 0)), (8, (18, 1)), (16, (18, 1)), (17, (18, 2)), (279, (18, 31)), (280, (19, 0)),
    (839, (19, 63)), (840, (20, 0)), (3712, (24, 63)), (3713, (25, 0)), (3895, (25, 20)),
    (3896, (25, 21)), (3898, (25, 21)),
];
#[test] fn u2e_effect_ticks_publish_the_ports_positions() {
    let mut m = Music::new(MUSIC0, &U2E_START).unwrap();
    for (tick, pos) in U2E_ANCHORS {
        while m.effect_tick() < tick { m.poll(); }
        assert_eq!(m.position(), pos, "at effect tick {tick}");
    }
}
#[test] fn the_u2e_gate_opens_on_tick_280() {
    let mut m = Music::new(MUSIC0, &U2E_START).unwrap();
    while m.effect_tick() < 280 {
        assert!(m.position().0 <= 18, "early gate at {}", m.effect_tick());
        m.poll();
    }
    assert_eq!(m.position(), (19, 0));
}
```

- [ ] **Step 2:** Run `cargo test -p srr-music u2e`. Expected: FAIL to compile.
- [ ] **Step 3: Implement**, then find `tick_offset`. Try values from 0 to 20 and take the one
  for which every anchor matches. Expect 11. If no value fits, stop and report. Do not loosen the
  test.
- [ ] **Step 4:** Run `cargo test -p srr-music`, then the gate. Expected: all pass.
- [ ] **Step 5: Commit:** "srr-music: U2E start, MUSIC0 from order 18, pinned to the port's rows".

### Task 2: `effects/u2e`, the scene, the replay, the extended scene and the timeline

**Files:**
- Create the assets: `assets/VISU/C/SCENE/U2E.00M`, `U2E.0AA`, `U2E.0AB` and `U2E.001`–`U2E.042`
  (45 files, 157,009 bytes). Copy them byte for byte from the port's `assets/VISU/C/SCENE/`. Add
  their rows to `assets/PROVENANCE.md` with each file's SHA-256 (spec §2 lists three of them).
- Create: `effects/u2e/Cargo.toml` (srr-core, srr-gpu, wgpu, bytemuck, anyhow, sr-assets;
  dev: sha2), `effects/u2e/src/{lib.rs,scene.rs,replay.rs,extended.rs,timeline.rs}`
- Modify: the root `Cargo.toml` (`u2e = { path = "effects/u2e" }` in `[workspace.dependencies]`)
- Test: unit tests in each module

**Interfaces:**
- `scene::FILES: [(&str, &[u8]); 45]` (`include_bytes!`) and `scene::Scene`:
  - `master: sr_assets::visu::Master`;
  - `objects: Vec<Rc<ObjectData>>`, one per distinct file;
  - `instances: Vec<InstanceInfo { object: usize, name: Vec<u8> }>`, with the camera at 0;
  - `animation: Animation`.
  - `Scene::load() -> anyhow::Result<Scene>` follows `parts/visu/mod.rs` `load_scene`: duplicate
    numbers share an object.
- `scene::palette() -> [[u8; 3]; 256]`: `U2E.00M`'s palette, patched as `u2e.rs`
  `patched_palette` does (252 and 255 black, 253 and 254 white).
- `replay::Mat { pub m: [i32; 9], pub x: i32, pub y: i32, pub z: i32 }`.
- `replay::Replay { pub cam: Vec<Mat>, pub r0: Vec<Vec<Mat>>, pub on: Vec<Vec<bool>> }`:
  - indexed by state s in 0..=1801, where state 0 is the reset scene;
  - built by `Replay::new(&Scene)` with `Scene::step_frame`'s semantics: the toggle first, then
    the wrapping deltas; object 0's deltas go to `cam`; the END frame is not applied;
  - `fov` is asserted to be `0x1c` in every frame.
- `extended::Extended`, owned by `Timeline` (`Timeline::extended(&self) -> &Extended`):
  - built once by `Extended::new(&Replay) -> Extended`;
  - holds the kinds, each instance's on spans, the static poses, and the bridges with their
    excluded states.
- `extended::Set { Stream, Extended }` (re-exported as `fixed::Set` in Task 3).
  `extended::set_for(frame: &Framing) -> Set` gives `Stream` when `fit_inside(320.0, 180.0)`
  lies within 320 × 240 units, else `Extended`.
- `extended::Kind { Static, Hold, Vehicle }`:
  - `extended::classify(&Replay) -> Vec<Kind>`, indexed by instance;
  - Hold = instances 2 and 57; Vehicle = 28, 35, 51 and 52 (asserted to be exactly the instances
    whose `r0` changes while on).
- `extended::Pose { pub m: [f64; 9], pub t: [f64; 3] }` (r0 in float, 1.0 = 16384).
- `extended::pose(&self, instance: usize, s: f64) -> Option<Pose>`, with the spec §4.4 rules:
  - Static: the first on-state pose, always;
  - Hold: the pose clamped to its span;
  - Vehicle: lerped inside spans (both neighbours on); bridged over gaps of at most 160 states
    except the excluded states (spec §4.4: instance 52 has no bridge; `s01` is absent at 648, 791,
    792 and 1498; instance 51 at 1287); `None` elsewhere.
- `extended::pose_int(&self, instance: usize, n: u32) -> Option<replay::Mat>`: the integer pose at
  whole state n, for `fixed`. It is the replay's `r0` where the instance is on; elsewhere the
  rounded float pose.
- `extended::stream_on(&self, instance: usize, n: u32) -> bool`.
- `timeline::{GATE: i64 = 280, FIRST_CITY: i64 = 282, LAST_STATE: u32 = 1801, FADE_START: i64 = 3882, DURATION_TICKS: f64 = 3899.0}`.
- `timeline::Phase { Intro, City, Fade }`.
- `timeline::U2eState`:
  - `phase: Phase`;
  - `intro: (f32, f32)` = (column, sides), in 6-bit units;
  - `s: f64`;
  - `whole: u32` (⌊s⌋);
  - `camera: CameraPose { pub r: [f64; 9], pub p: [f64; 3] }` (world→camera rotation and world
    position, interpolated per spec §4.3);
  - `fade: f32` (n);
  - `style: Style`.
- `timeline::Timeline::new() -> Timeline` loads the scene and runs the replay once.
  `Timeline::at(&self, ticks: f64, style: Style) -> U2eState`, per spec §3, §4.2, §4.3 and §4.7.
  `at` from 3899 on returns the state at 3898.

- [ ] **Step 1: Write the failing tests:**
  - `the_scene_is_the_u2e_city`:
    - `instances.len() == 58`; 42 distinct objects with 1,796 vertices and 987 faces in all;
    - nine instances whose name byte 1 is `_`; instance 28's name is `"s01"` (quotes included);
    - 1,802 frames with the last `end`; `palette()[25] == [53, 53, 53]`;
      `palette()[254] == [63, 63, 63]` and `palette()[255] == [0, 0, 0]`.
  - `the_replay_has_1801_states_and_a_smooth_camera`:
    - `cam.len() == 1802`;
    - between consecutive states 1..=1801, the camera's world position moves at most 802 units,
      its forward axis turns at most 3.2° and its full rotation at most 4.5°;
    - at every state's midpoint, the lerp + Gram–Schmidt rotation is within 1e-3 rad of a slerp;
    - the world z of the camera's position is about 1,250 at state 1 (within 50) and 241 (within
      5) at its minimum, at state 1515.
  - `six_instances_move`: `classify` gives Hold for {2, 57}, Vehicle for {28, 35, 51, 52} and
    Static for the other 51. The on spans of instance 28 are exactly [14, 647], [793, 1497] and
    [1635, 1762].
  - `bridges_pass_through_their_ends`:
    - `pose(28, 647.0)` equals the replay's r0 at 647, and `pose(28, 793.0)` equals it at 793;
    - `pose(28, 720.0)` is `Some`; `pose(28, 13.0)`, `pose(28, 648.0)`, `pose(28, 792.0)` and
      `pose(28, 1763.0)` are `None`;
    - `pose(35, 700.0)` is `None` (its gap is too long), and so are `pose(52, 1087.0)` and
      `pose(51, 1287.0)`;
    - `pose(2, 100.0) == pose(2, 602.0)`.
  - `bridges_stay_out_of_the_exporters_frame`: over every bridged state, project each bridged
    vehicle's vertices with the camera at that state, in the exporter's frame (x′ = 446X/Z + 160,
    y′ = 391Y/Z + 100, Z > 256). No vertex lies in x′ ∈ [0, 320), y′ ∈ [0, 200). The Python model
    hit it at 17 states (instance 52 at 1084–1091 and 1097–1100; `s01` at 648, 791, 792 and 1498;
    instance 51 at 1287), which spec §4.4 excludes.
  - `the_shape_picks_the_set`: `set_for` gives `Stream` at 320×180, 1920×1080, 320×240 and
    320×200, and `Extended` at 180×320 and 2560×1080.
  - `the_timeline_follows_the_ports_ticks`:
    - `at(48.0)` and `at(49.0)` are Intro with classic column 0 and 63;
    - `at(72.0)` classic sides are 10 (step 5) and `at(98.0)` sides 62;
    - `at(99.0)` sides 63;
    - smooth `at(20.0)` column 40 and `at(85.5)` sides 37.0;
    - `at(281.9)` is Intro; `at(282.0)` is City with `s == 1.0`; `at(2300.0).s == 1010.0`;
    - `at(3882.0)` is Fade with n 0 and `s == 1801.0`; `at(3890.0)` has n 8;
    - `at(5000.0) == at(3898.999)`, in both styles.
  - `classic_takes_whole_states`: classic `at(1401.0).whole == 560` and its `s == 560.5`.
- [ ] **Step 2:** Run `cargo test -p u2e`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.** Copy the assets and update PROVENANCE.md.
- [ ] **Step 4:** Run the tests and the gate. Expected: pass.
- [ ] **Step 5: Commit:** "u2e: the scene, the stream replay, the extended scene and the timeline".

### Task 3: `fixed`, the CPU reference and the exact port oracle

**Files:**
- Create: `effects/u2e/src/fixed/{mod.rs,math.rs,light.rs,order.rs}` (from the port's
  `parts/visu/math.rs`, `draw.rs` `poly_flags`/`cull`/`light`/`normallight`, and `mod.rs`
  `order_instances`/`pick_list`/`draw_instance`)
- Create: `effects/u2e/src/reference.rs` (from the port's `parts/visu/draw.rs`: `clip_and_fill`,
  the near and 2-D clippers, `fill_flat` and `fill_gouraud`, with `Page`)
- Test: unit tests in each module; `effects/u2e/tests/port_oracle.rs`

**Interfaces:**
- Consumes `extended::Set` (Task 2), re-exported as `fixed::Set`.
- `fixed::DrawFace { pub instance: usize, pub face: usize, pub flat: u8, pub gouraud: Option<[u16; 16]>, pub sides: u8 }`.
- `fixed::draw_list(scene: &Scene, ext: &Extended, n: u32, set: Set) -> Vec<DrawFace>`: the
  integer pipeline at whole state n, with currframe 2n:
  - the U2E `order_instances` (`_` → 1e9; `s01` → 1 while 1800 < 2n < 2200; the stable
    descending insertion sort);
  - for each instance in order, `rotate_vertices` and `rotate_normals` on `r = cam ∘ r0`
    (`apply_matrix`), then `pick_list`, then each listed face that `cull` keeps;
  - no outcode culls other than the face/object ones `fixed::reference_frame` keeps (below);
  - `flat` is `base + light(face normal)`; `gouraud` holds the per-vertex `(base + light) << 8`
    (`F_DEFAULT = 0xF001`).
  - For `Set::Stream`, the instances are the stream's on set and the poses the replay's; for
    `Set::Extended`, the poses are `pose_int`.
- `reference::frame(scene: &Scene, ext: &Extended, n: u32) -> Vec<u8>`: 64,000 indices of a page
  cleared to 255 and drawn as `Driver::draw_frame` draws:
  - window `(0, 319, 25, 174, 512, 9_999_999)` and `camera_angle(0x1c00, 225)`;
  - `Set::Stream`;
  - the object-level `project_all` early-out and the per-face screen-flag cull, as the port does.
- `reference::rgb(indices: &[u8], dac: &[[u8; 3]; 256]) -> Vec<u8>`: each 6-bit value v written
  as `round(v·255/63)`, i.e. `(v * 259 + 33) >> 6`.
- `timeline::fade_dac(n: u32) -> [[u8; 3]; 256]`: classic's rotated fade (spec §4.7). n = 0 is the
  main palette.

- [ ] **Step 1: Write the failing tests:**
  - `camera_angle_gives_the_shipped_multipliers`: `camera_angle(0x1c00, 225) == (446, 391)`; the
    window's `add_x, add_y` are `(159, 99)`.
  - Adapt the port's `math.rs` and `draw.rs` unit tests for every transliterated function
    (`apply_matrix`, `rotate_*`, `project`, `single_z`, `light`, `cull`, the clippers, the
    fillers).
  - `the_name_hack_forces_s01s_distance_only_in_its_window`: `s01`'s sort distance is 1 at state
    1000, and its `single_z` at states 900 and 1100. At 1000 it is drawn after every object farther
    than 1; `talot01` (states 1063–1072) and `plushouse` (1076–1082) still sort after it.
  - `the_reference_matches_the_ports_frames` (in `tests/port_oracle.rs`): for each row of spec
    §5's state table, `sha256(reference::frame(…, s))` equals the listed `.idx` hash (states 1,
    151, 451, 951, 1000, 1151, 1451, 1700, 1801).
  - `the_fade_matches_the_ports_rgb`: `sha256(reference::rgb(&frame(1801), &fade_dac(n)))` for
    n = 0, 8 and 16 equals spec §5's `.rgb` hashes for boots 4300, 4308 and 4316.
- [ ] **Step 2:** Run `cargo test -p u2e`. Expected: FAIL.
- [ ] **Step 3: Implement.** If a hash fails, diff the page against the port's dump. Regenerate it
  with `secondreality --part u2e --headless --no-audio --dump-frames <698+2s> --dump-dir <scratch>`.
  Do not change the expected hash. The port is the oracle.
- [ ] **Step 4:** Run the tests and the gate. Expected: pass.
- [ ] **Step 5: Commit:** "u2e: the VISU integer pipeline and the CPU reference, exact against
  the port".

### Task 4: the GPU pass, the intro and classic

**Files:**
- Create: `effects/u2e/src/{pass.rs,mesh.rs,u2e.wgsl}`
- Test: `effects/u2e/tests/u2e_golden.rs` (the classic half), plus `tests/golden/u2e-*-classic-*.png`

**Interfaces:**
- `mesh::Vertex` (`#[repr(C)]`, Pod):
  - `pos: [f32; 3]`: camera space (X, Y, Z), Y down;
  - `colour: f32`: the classic 8.8 index as a float;
  - `normal: [f32; 3]`: the rotated normal, for smooth;
  - `face: [u32; 4]`: palette base, ramp length, a flags word (flat / Gouraud / shade bits) and
    the coplanar layer;
  - `flat_shade: f32`.
- `mesh::build(tl: &Timeline, state: &U2eState, set: Set) -> Vec<Vertex>`:
  - the interpolated float poses at s (spec §4.3), over `set` (the pass passes
    `set_for(frame)`; tests may pass either);
  - faces from `fixed::draw_list(…, whole, set)` in its order, for classic decisions;
  - the float facing at s drops back faces;
  - each polygon fan-triangulated.
- `pass::U2ePass` with `fn new(gpu: &Gpu) -> U2ePass` (uploads the palette) and
  `fn draw(&mut self, gpu: &Gpu, enc: &mut wgpu::CommandEncoder, target: &Target, state: &U2eState, xform: [f32; 4])`.
- `pass::view_transform(frame: &Framing) -> [f32; 4]`: scale and offset from (u, v) through
  `fit_inside(320.0, 180.0)`, centred on (160, 90).
- `pass::ORIGINAL_GRID: [f32; 4]`: maps u ∈ [0, 320) and v ∈ [0, 180) (v = 1.2·(row − 25), i.e.
  rows 25–174) onto a 320 × 150 target. `view_transform` and the grids take (u, v) in square units.
- The shader:
  - u = x′ + δx and v = 1.2·(y′ + δy − 25), with x′ = 446X/Z + 159 and y′ = 391Y/Z + 99;
  - clip = (xform applied to (u, v)) · Z, with z_clip = Z − 512 for classic (near clip, no depth
    test);
  - classic's fragment: flat faces read `pal[index]`; Gouraud faces read
    `pal[⌊colour / 256⌋]` with `@interpolate(linear)`;
  - then `/63`, the sRGB decode (`srr_gpu::srgb::with_wgsl`), and classic's rotated fade DAC
    (`fade_dac(n)`) as the palette during the fade;
  - the intro entry point: column u ∈ [68, 253) at full height, sides elsewhere (spec §4.2).
    Classic aliases at pixel centres; smooth (Task 5) uses exact coverage.
  - Classic renders into `target.view` with 1 sample, all faces in one draw call, no depth
    attachment.

- [ ] **Step 1: Write the failing tests:**
  - `classic_matches_the_reference_on_the_original_grid`: for the nine oracle states, render
    classic at whole state s through `ORIGINAL_GRID` into a 320 × 150 target, with
    `mesh::build(…, Set::Stream)`. Compare each pixel with `pal[reference[(row + 25)·320 + x]]`,
    decoded and encoded to 8 bits, within 3/255. At most 5% may differ. Record the measured shares
    in a comment. First choose δx, δy ∈ {0, 0.5} as the pair with the fewest differences over the
    nine states, and record the choice in the spec §4.1.
  - Goldens, classic: ticks 85, 284, 1400, 2300, 3700 and 3890 at 320×180 and 180×320, through
    `golden::check("u2e-{tick}-classic-{w}x{h}", …)`.
  - Golden-free:
    - `classic_is_black_then_white`: tick 20 all black; ticks 200 and 3898 all white, at 320×180,
      180×320 and 320×240;
    - `the_first_wall_fills_the_view`: tick 284, 320×180, at least 95% of pixels equal `pal[26]`;
    - `the_void_above_the_logo_is_black`: tick 3700, 180×320, the top 32 rows are black.
- [ ] **Step 2:** Run `cargo test -p u2e --test u2e_golden`. Expected: FAIL to compile.
- [ ] **Step 3: Implement**, then run once with `SRR_BLESS=1` and **look at every blessed PNG**
  (Read the image files):
  - 85: a white column in the middle third on grey sides, full height, no bars;
  - 284: a near-white wall filling the frame;
  - 1400: roofs from above, with slabs, black streets and the small chrome ship;
  - 2300: pastel blocks from above, with the ship;
  - 3700: "Future Crew" lettering on black;
  - 3890: the same lettering on mid-grey, lighter.
  The portrait images show the same scenes with more city, or more void, above and below.
  Compare each by eye with the port's frame at boot 418 + tick: `secondreality --part u2e
  --headless --no-audio --dump-frames 503,702,1818,2718,4118,4308 --dump-dir <scratch>` writes
  320×200 `.rgb`; convert to PNG. Only then commit them.
- [ ] **Step 4:** Run without `SRR_BLESS`, then the gate. Expected: pass.
- [ ] **Step 5: Commit:** "u2e: the intro and classic's painter pass, matched to the reference".

### Task 5: smooth: depth, per-pixel lighting, the world pass

**Files:**
- Modify: `effects/u2e/src/{pass.rs,mesh.rs,u2e.wgsl}`
- Create: `effects/u2e/src/coplanar.rs`
- Test: the smooth half of `effects/u2e/tests/u2e_golden.rs`, plus `tests/golden/u2e-*-smooth-*.png`

**Interfaces:**
- `coplanar::layers(object: &ObjectData) -> Vec<u8>`: for each face, the number of earlier faces
  in `ORD0` order in the same plane. This is an approximation: the original draws the list
  `pick_list` chose, one of up to 9 per object, and that list may order a coplanar pair
  differently. The faces counted lie in the same plane (normals within 1e-3 after normalising,
  plane offsets within 2 units) and their polygons overlap. Object layers: the nine `_` instances get 0–8 in
  instance order, and every other instance 0.
- The smooth pipelines:
  - **World pass:** full screen, into `msaa_view` (or `view` when the target has 1 sample), with
    depth. It takes the same fade uniform as the objects (spec §4.7: `min(63, c + 4n)` in display
    units). The road plane at world z = −152 is shaded (5, 5, 7) and hazed linearly to the horizon
    colour (6, 8, 12) over distances 20,000–200,000, with depth `512/Z_cam`. The sky blends from
    the horizon colour to black at 30° elevation, with depth 0. Both come from the inverse of the
    interpolated camera and the §4.1 projection. Name the colours as constants.
  - **Object pass:**
    - reversed-Z depth, compare `Greater`, with `z_ndc = 512/Z · (1 + (16·object layer + face
      layer)·2⁻²⁰)`;
    - 4× MSAA, `@interpolate(perspective)` normals;
    - the original's light in float: `b = 128 + (n·L)/2²¹`, then shade = clamp(b/2^k, 1, 30)
      with k = 5, 4, 3 by the shade bits, or 1 with none;
    - the ramp `pal[base + shade]` lerped between neighbouring entries in display units, never
      past `base + 7/15/30`;
    - then the fade `min(63, c + 4n)`, `/63` and the decode.
  - **Intro, smooth:** the column fades in (spec §4.2) and its edges are exact coverage.

- [ ] **Step 1: Write the failing tests:**
  - `coplanar_layers_follow_the_list_order`: `kulmatalot` (`U2E.021`) has at least one face with
    layer ≥ 1. `Building08` (`U2E.004`) has none.
  - `coplanar_order_agrees_with_the_picked_lists`: at states 300, 800, 1000 and 1400, for every
    drawn object, every overlapping coplanar pair keeps its `ORD0` relative order in the list
    `pick_list` chose. Record any exceptions in the test as known approximations, and report them.
  - Goldens, smooth: the same six ticks at both shapes, `u2e-{tick}-smooth-{w}x{h}`.
  - Golden-free:
    - `smooth_is_white_in_the_hold_and_at_the_end`: ticks 200 and 3898;
    - `the_road_fills_the_void_in_portrait`: tick 1400, 180×320 smooth, under 2% of the bottom
      quarter's pixels are pure black;
    - `smooth_fades_the_column_in`: tick 16, 320×180, the column's centre pixel is grey (6-bit
      value 32 within 1) and a side pixel is black.
- [ ] **Step 2:** Run. Expected: FAIL.
- [ ] **Step 3: Implement.** Bless and **look at every PNG**:
  - the same scenes as classic, with smooth shading on the trees and the ship;
  - no z-fighting speckle on the slabs or on the building details at 4× zoom;
  - a dark road in the streets, and a dark sky at the horizon.
  Tune the world colours only if the look-check needs it, and say so in the commit.
- [ ] **Step 4:** Run without `SRR_BLESS`, then the gate. Expected: pass.
- [ ] **Step 5: Commit:** "u2e: smooth's depth, lighting ramps, road and sky".

### Task 6: the `U2e` effect and the registry entry

**Files:**
- Create: `effects/u2e/src/effect.rs`
- Modify: `effects/u2e/src/lib.rs`, `bins/remastered/Cargo.toml` (add `u2e.workspace = true`),
  `bins/remastered/src/registry.rs`, and `bins/remastered/src/assets.rs` (serve `"MUSIC0"` if not
  already served)
- Test: `effects/u2e/tests/effect.rs`; the unit tests in `registry.rs` and `assets.rs`

**Interfaces:**
- `u2e::U2e`, with `fn new(style: Style) -> U2e` and `impl Effect<Gpu>`:
  - `duration() = Time::from_ticks(3899.0)` and `name() = "u2e"`;
  - `prepare` builds the `Timeline` and the `U2ePass`, once;
  - `render` records and submits its own encoder, works with a target of any sample count, and
    uses `view_transform(frame)`.
- An `EffectEntry` in `registry::EFFECTS`: `name: "u2e"`, `title: "U2E - city flight"`,
  `music: srr_music::U2E_START`, `make: |style| Box::new(u2e::U2e::new(style))`.

- [ ] **Step 1: Write the failing tests:**
  - `the_effect_is_u2e_and_lasts_3899_ticks`;
  - `rendering_is_a_pure_function_of_time`: with a 4-sample target at 320×180, tick 3000 rendered
    cold equals tick 3000 rendered after ticks 0, 1000 and 2000, in both styles; the same at
    180×320;
  - `after_the_end_the_last_frame_holds`: ticks 3898.9, 3899 and 5000 give equal frames;
  - `the_effect_draws_the_pass_goldens`: tick 1400 through `Effect::render`, both styles, 320×180,
    matches `u2e-1400-{style}-320x180`;
  - in `registry.rs`:
    - `u2e_starts_at_music0s_order_18`: `find("u2e")` has `music.song == "MUSIC0"`,
      `order == 18` and `pre_roll == 10`;
    - the unknown-part test now uses `"u2a"` as its unknown name, whatever name it uses when this
      task runs;
  - in `assets.rs`: `module("MUSIC0").is_some()` and `MUSIC0.len() == 391_312`.
- [ ] **Step 2:** Run `cargo test -p u2e --test effect` and `cargo test -p remastered`. Expected:
  FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** Run the tests and the gate. Then, by hand:
  - `cargo run --release -p remastered -- --part u2e`, then again with `--aspect 9:16` and with
    `--style classic`: a window should play the part with its music;
  - `SRR_EXPORT_LIMIT=8 cargo run --release -p remastered -- --part u2e --export out/u2e.mp4 --size 3840x2160 --fps 120`,
    and a 2160x3840 one, with `SRR_EXPORT_LIMIT=60` for the end. Extract and read a frame near
    5 s and one near 53 s from each with ffmpeg.
  - These should be heard on their cues: the music gate and the first wall (4.0 s), and the fade
    to white (55.4–55.6 s). Smoothness at 120 Hz is checked by the user on a native desktop;
    note that in the report.
- [ ] **Step 5: Commit:** "u2e: the U2e effect and its registry entry".

### Task 7: the README

**Files:**
- Modify: `README.md`

- [ ] **Step 1:** Add U2E (the city flight) to the opening list of effects, and `u2e` to the
  `--part` names.
- [ ] **Step 2:** Check that every name in `registry::EFFECTS` appears in the README's `--part`
  list.
- [ ] **Step 3: Commit:** "README lists U2E".
