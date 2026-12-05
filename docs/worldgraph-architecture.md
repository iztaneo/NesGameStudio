# NesGameStudio 4.0 — WorldGraph & Level Architecture Contract (`W0`)

> **Status:** `SPECIFICATION / CONTRACT (W0)` — Components for `W1`–`W10` documented below are **`PROPOSED`** until implemented, compiled, and verified by their phase gates (`T01`–`T70`).
> **Baseline audited (`HEAD`):** `399e75a3bd82285e95ce5583c9691364e9f98de6` (`master`, code baseline `e63523e` / G7, 12/12 pre-existing unit tests passing).
> **Authorized repository:** `iztaneo/NesGameStudio` exclusively (`NesEmuRust` is treated strictly as an external black-box dependency).

---

## 1. Baseline Protection & Non-Rewrite Registry (`W0`)

The following existing subsystems in `NesGameStudio` are functional in `HEAD` and **MUST NOT be deleted or globally rewritten**; `NesGameStudio 4.0` integrates via bounded new modules and minimal additive adapters:

| Subsystem | Protected Files in `HEAD` | Integration Rule |
| :--- | :--- | :--- |
| **Audio Jukebox 2.1 (`A1–A6`)** | `src/runtime/jukebox_apu.rs`, `src/editors/audio.rs` | Untouched; covered by regression `T66`. |
| **Graphic Asset Inspector 2.2 (`G0–G7`)** | `src/editors/graphics.rs`, `src/graphics/{mod,oam_inspector,metasprite,animation,replacement}.rs` | Preserved as Asset Studio (`T65`); only optional contextual navigation from Level Studio is allowed. |
| **Legacy/Remaster C Exporter** | `src/codegen.rs` (`generate_modified_c_file`, `compile_and_run_modified_c`) | Never inject New-Game runtime code by text replacement here; New-Game codegen (`W7`) uses a separate pipeline. |
| **ROM Loader & Exploratory Captures** | `src/parser.rs`, `src/project.rs` (`CapturedScene`, `capture_current_live_scene`, `auto_discover_more_scenes_without_playing`) | `CapturedScene` remains evidence only; never auto-promoted to confirmed `LevelDefinition`. |
| **Workspace Manager (`G0`)** | `src/workspace.rs` (`WorkspaceTemplate`, `WorkspacePaths`, `save_workspace`, `load_workspace`) | Extended additively in `W2` (`world/`, `levels/`, `scripts/`); legacy `.ngs.json` workspaces continue to load without inventing levels (`T12`, `T16`). |

### Verified Host Build Environment (`D2`)
- **Rust Toolchain:** `stable-x86_64-pc-windows-msvc` (`12 passed; 0 failed` in baseline `cargo test`).
- **Native C Compiler Located on Host:** MSVC Build Tools x64 via `C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat` (`cl.exe`). Note: `src/codegen.rs` currently checks `C:\Program Files\Microsoft Visual Studio\2022\BuildTools\...` (64-bit Program Files) and `gcc`; `W7`'s `NewGameCodegen` compiler discovery must include `Program Files (x86)` BuildTools as well as `PATH` compilers, and report `NOT RUN` honestly if invoked on a machine without a C compiler.

---

## 2. Core Architectural Separation: Containment Hierarchy vs. Playable Navigation

`WorldGraph` separates **structural containment** from **playable navigation**:

1. **Containment Hierarchy (`WorldNode.parent_id`) — Acyclic Tree (`DAG / Tree`)**
   - Organizes content: `Game Root` → `World` → `Region` → `Level` → `Section` / `Room` / `Minigame` / `Cutscene`.
   - **Invariant:** Containment cycles (`A` contains `B` which contains `A`) are **strictly illegal** (`T03`).
   - A `256×240` NES viewport is **not** automatically a `WorldNode`: a single scrolling `Level` may span many virtual screens (e.g., `1024×240` or `2048×480`) without creating hundreds of graph nodes (`T21`).

2. **Navigation Graph (`WorldTransition`) — Directed Multigraph with Legal Cycles**
   - Connects typed exit ports (`NodeId` + `PortId`) to typed entry spawns (`NodeId` + `SpawnId`).
   - Supports non-linear routes, secret exits (`A → C → B`), backtracking (`A ↔ B`), hubs, rooms, and conditional guards evaluated exclusively via `NGScript` `on_request` handlers (`T02`, `T04`, `T27`).
   - Multiple distinct portals between the same pair of nodes are legal and keep distinct `TransitionId`s (`T19`).

---

## 3. Canonical Native Data Contracts (`PROPOSED` — Target `W1`–`W5`)

All cross-references use persistent, rename-safe `StableId` newtypes (`ProjectId`, `NodeId`, `TransitionId`, `PortId`, `SpawnId`, `LevelId`, `LayerId`, `TilesetId`, `GraphicAssetId`, `MetatileId`, `ObjectId`, `ScriptId`, `HandlerId`, `FlagId`, `GameplayProfileId`). `Vec` indices, display names, file paths, or RGB hashes are **never** used as identity (`T05`, `T10`, `T41`).

| Contract Type | Responsibility | Key Invariants |
| :--- | :--- | :--- |
| `WorldDocument` | Top-level container (`schema_version`, `project_id`, `root_node`, `nodes`, `transitions`, `profiles`, `levels`, `scripts`, `flags`, `view_layout`). | Validated atomically; `view_layout` stores 2D editor coordinates only and never alters game logic (`T18`, `T20`). |
| `WorldNode` | Node in the containment tree (`id`, `parent_id`, `kind`, `display_name`, `ports`, `spawns`, `level_id`, `gameplay_override`, `source`). | `kind` ∈ `{Root, World, Region, Level, Room, Section, Minigame, Cutscene}`; acyclic `parent_id`. |
| `WorldTransition` | Directed navigation edge (`id`, `from_node`, `from_port`, `to_node`, `to_spawn`, `activation`, `guard`, `source`). | `from_port` must belong to `from_node`; `to_spawn` must belong to `to_node` (`T06`, `T07`). |
| `GameplayProfile` | Composable camera (`SideScroll`, `TopDown`, `StaticRoom`, `AutoScroll`, `Custom`), movement/control axes, physics/gravity, and active gameplay capabilities. | Deterministic inheritance `Root → World → Region → Level → Section` with explicit per-node override (`T08`, `T09`). Never dispatched by commercial game title. |
| `LevelDefinition` | Authoritative stage geometry (`id`, `topology`, `bounds`, `gameplay_profile`, `tilesets`, `metatiles`, `layers`, `objects`, `spawns`). | Supports maps arbitrarily larger than `256×240`; sparse or bounded storage without copying tile bitmaps into cells (`T21`–`T26`). |
| `MapCell` & `MetatileDefinition` | Cell reference (`Empty`, `Tile(GraphicAssetId)`, `Metatile(MetatileId)`) + per-cell collision/flags; explicit metatile composition of non-contiguous tiles. | Painting one `MapCell` modifies only that cell instance, never the shared `GraphicResource` or PRG-ROM bytes (`T22`, `T23`, `T25`). |
| `PlacedObject` & `ComponentData` | Placed entity/trigger (`id`, `name`, `asset`, `transform`, `components`, `script_bindings`). | Generic component vocabulary (`Transform`, `Renderer`, `Collider`, `Movement`, `PlayerController`, `Health`, `TriggerRegion`, `Portal`, `NPC`, `Projectile`) (`T28`). |
| `ScriptBinding` | Typed link (`id`, `owner`, `event`, `script`, `handler`). | Validated against registered `ScriptDocumentRef` and `HandlerId` (`T30`). |

---

## 4. Provenance & Epistemic States (`SourceEvidence`)

Every `WorldNode`, `WorldTransition`, and reconstructed map region carries explicit provenance so imported ROM observations are never confused with confirmed level data:

| Provenance State | Meaning | Permitted Operations |
| :--- | :--- | :--- |
| **`Authored`** | Created directly by the user in a New Game or explicit overlay. | Full editing and native C compilation (`W1`–`W7`). |
| **`Observed`** | Directly captured from runtime execution (`CapturedScene` / savestate / VRAM snapshot) with neutral labeling. | Evidence inspection; cannot be called a complete level without bounds/transitions (`W8`). |
| **`Inferred`** | Proposed by scroll alignment or candidate transition heuristics (`W8`) with recorded confidence and method. | Must be rendered visually distinct from confirmed data; subject to user confirmation or rejection (`T52`–`T57`). |
| **`UserConfirmed`** | Previously `Observed` or `Inferred` element explicitly verified/linked by the user (`W8`). | Recorded separately from automatic inference for full auditability (`T58`). |
| **`Unknown`** | Unobserved map area, unresolved coordinate, or unverified binary origin. | Preserved honestly as unknown; never filled with invented tiles or destructive PRG patches (`T55`, `T61`). |

---

## 5. Export Targets & Capability Honesty (`W7` / `W9`)

| Target / Export Route | Phase | Honest Scope & Gate |
| :--- | :---: | :--- |
| **`export_new_game_native` (`PC Native C99/C11`)** | `W7` (`PROPOSED`) | Primary target. Generates pure C99/C11 (zero 6502 CPU emulation) for `WorldGraph` + `LevelDefinition` + `NGScript` + `ngs_scripts_registry.h`, compiled to a native `.exe` and verified in execution (`T45`–`T51`). |
| **`export_rom_overlay_preview`** | `W9` (`PROPOSED`) | Non-destructive overlay on top of an imported ROM (`EditableVisualOnly` / `ExecutableOverlay`), preserving the base ROM byte-for-byte (`T59`, `T60`, `T63`). |
| **`export_verified_legacy_patch`** | `W9` (`PROPOSED`) | Enabled **only** when binary origin, uniqueness, size bounds, and format are verified (`VerifiedNativePatch`); otherwise blocked with explicit diagnostic (`T61`, `T62`). |
| **Standalone New 6502 `.NES` ROM / GPU `HD-2D`** | Post-`W10` (`PROPOSED`) | Explicitly out of scope for `W0`–`W7`; synthetic `.nes` scaffolding in `G0` is never advertised as a general new-game NES compiler. |
