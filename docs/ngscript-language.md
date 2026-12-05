# NGScript 1.0 — Language Specification (`ENGLISH ONLY`)

> **Status:** `NORMATIVE SPECIFICATION (W0)` — Lexer, parser, semantic analyzer, C99/C11 transpiler, registry generator, and `NGScript Studio` are **`PROPOSED` for `W6`**, and runtime dispatch is **`PROPOSED` for `W7`**.
> **Current repository state (`HEAD`):** `workspace::create_workspace_for_new_game()` writes a comment-only placeholder `scripts/main_behavior.ngscript`. No `.ngscript` parser or compiler exists yet in `W0`/`W1`.

---

## 1. Mandatory Language Policy: `ENGLISH ONLY`

1. **Official Name & Extension:** `NGScript` (never `NGSScript`), source files use `.ngscript` (UTF-8).
2. **100% English Syntax:** All reserved keywords, event names, types, built-in standard library functions, named parameters, built-in constants, and compiler diagnostics are **exclusively in English**.
3. **Zero Spanish Aliases or Translators:**
   - Tokens such as `entidad`, `estado`, `var_es`, `si`, `sino`, `cada`, `al_actualizar`, `al_colisionar_con`, `mover_x`, `perseguir`, `disparar`, `cambiar_estado`, `tiene_objeto`, `retornar`, `verdadero`, `falso` are **NOT part of NGScript** (`no alias` / `sin alias`).
   - When the `W6` parser encounters Spanish keywords in declaration/statement keyword position, it **must reject them with an explicit syntax/diagnostic error** (`T36`, `T37`), and Spanish function names as unknown symbols (`T38`).
   - No `translate_ngscript`, bilingual mode, dictionary plugin, or EN/ES language toggle may be created (`T39`).
4. **User Strings & Identifiers:**
   - Identifiers follow ASCII `[A-Za-z_][A-Za-z0-9_]*`.
   - String literals (`"..."`) are full UTF-8 and may contain dialogue or item labels in any human language (e.g., `"¡Hola mundo!"`, `"CopperKey"`) without altering the English-only grammar (`T40`), emitted with safe C string escaping.
5. **Single Compilation Pipeline (`PROPOSED` — `W6`/`W7`):**
   ```text
   .ngscript (EN source of truth)
     -> Lexer (tokens + byte/line/column spans)
     -> Parser (typed AST; visual block editor targets the exact same AST)
     -> Semantic Analyzer (types, StableId bindings, state/handler validation, capability matrix)
     -> C99/C11 Codegen (scripts/<script_id>.h / .c) + Registry (scripts/ngs_scripts_registry.h)
     -> NewGameRuntime deterministic dispatcher
   ```

---

## 2. Lexical & Syntactic Grammar (`NGScript 1.0 MVP` — `PROPOSED` for `W6`)

### 2.1. Reserved Keywords (English Only)
```text
entity      transition  state       var
if          else        every       return
true        false
on_spawn    on_update   on_collision
on_enter    on_exit     on_interact on_request
int         float       bool        string
```

### 2.2. Built-in Symbolic Constants
- `PLAYER`: typed target reference to the active player entity.
- `SELF`: typed reference to the owning entity instance.

### 2.3. Comments, Literals & Punctuation
- Line comments: `// ...` to end of line; block comments: `/* ... */`.
- Blocks are delimited exclusively with `{` and `}`; statements end with `;`; conditions in `if (...)` and `every(...)` require explicit parentheses. Indentation-based blocks (`cada 90 frames:`) are invalid.
- Operators (from highest to lowest precedence):
  1. Member access: `a.b` (bounded to typed entity/collision properties such as `other.tag`)
  2. Unary: `-expr`, `!expr`
  3. Multiplicative: `*`, `/`
  4. Additive: `+`, `-`
  5. Relational: `<`, `<=`, `>`, `>=`
  6. Equality: `==`, `!=`
  7. Logical AND: `&&`
  8. Logical OR: `||`

### 2.4. EBNF Grammar (`NGScript 1.0`)
```ebnf
program         = { top_decl } ;
top_decl        = entity_decl | transition_decl ;

entity_decl     = "entity" IDENT "{" { var_decl | state_decl | event_decl } "}" ;
transition_decl = "transition" IDENT "{" { var_decl | request_decl } "}" ;

var_decl        = "var" IDENT ":" type_name "=" expr ";" ;
type_name       = "int" | "float" | "bool" | "string" ;

state_decl      = "state" IDENT "{" { event_decl } "}" ;
event_decl      = event_header block ;
event_header    = "on_spawn"
                | "on_update"
                | "on_enter"  [ "(" IDENT ")" ]
                | "on_exit"   [ "(" IDENT ")" ]
                | "on_interact" [ "(" IDENT ")" ]
                | "on_collision" "(" IDENT ")" ;

request_decl    = "on_request" block ;

block           = "{" { stmt } "}" ;
stmt            = var_decl
                | assign_stmt
                | if_stmt
                | every_stmt
                | return_stmt
                | call_stmt ;

assign_stmt     = IDENT "=" expr ";" ;
if_stmt         = "if" "(" expr ")" block [ "else" ( if_stmt | block ) ] ;
every_stmt      = "every" "(" INT_LIT ")" block ;
return_stmt     = "return" expr ";" ;
call_stmt       = IDENT "(" [ arg_list ] ")" ";" ;

arg_list        = arg { "," arg } ;
arg             = [ IDENT "=" ] expr ;
```

---

## 3. Canonical MVP Fixture (`W6` / `T31`–`T35`)

```ngscript
entity Guard {
    var health: int = 100;

    state Patrol {
        on_update {
            move_x(speed = 1.5);
            every(90) {
                shoot("Arrow", target = PLAYER, speed = 4.0);
            }
            if (health < 50) {
                change_state(Alert);
            }
        }
    }

    state Alert {
        on_update {
            chase(PLAYER, speed = 2.0);
        }
    }

    on_collision(other) {
        if (other.tag == "PlayerProjectile") {
            health = health - 10;
        }
    }
}

transition DungeonGate {
    on_request {
        return has_item("CopperKey");
    }
}
```

---

## 4. Deterministic Event & Standard Library Contracts (`PROPOSED` — `W6`/`W7`)

### 4.1. Lifecycle & Event Semantics
- **Initial State:** If an `entity` declares one or more `state` blocks, the first declared `state` is its initial active state on spawn. Top-level handlers on `entity` (such as `on_collision(other)`) apply regardless of active `state` unless overridden.
- **`every(N)` Timer Semantics (`T33`):** `N` must be a compile-time positive integer (`N > 0`). Each `every(N)` statement owns a deterministic per-instance frame counter initialized to `0` when entering its enclosing state/entity; each `on_update` increments the counter by `1` and executes the body when `counter % N == 0` (firing on frames `90, 180, 270, ...` for `every(90)`). Calling `change_state(TargetState)` resets timers of the newly entered state.
- **`on_request` Transition Guard (`T32`, `T46`, `T47`, `T69`):** Must return `bool` on all control paths, must be side-effect-safe with respect to triggering nested transitions (attempting to trigger another transition inside `on_request` or exceeding 1 transition per frame is rejected/blocked), and returning `false` leaves player position and level unchanged.

### 4.2. MVP Built-in Functions (Fixed Canonical Signatures)

| Function | Signature (Positional / Named Parameters) | Return | Required Capability / Semantics |
| :--- | :--- | :---: | :--- |
| `move_x` | `move_x(speed: float)` *(named `speed = ...` or positional)* | `void` | Requires `Movement` component; applies horizontal velocity for the frame. |
| `move_y` | `move_y(speed: float)` *(named `speed = ...` or positional)* | `void` | Requires `Movement` component; applies vertical velocity (e.g., `TopDown` / `AutoScroll`). |
| `chase` | `chase(target: TargetRef, speed: float)` *(`target` positional or `target = ...`, `speed` positional or `speed = ...`)* | `void` | Moves owning entity toward `target` (`PLAYER`) at `speed`. |
| `shoot` | `shoot(asset: string, target: TargetRef, speed: float)` *(`asset` positional or `asset = ...`; `target`, `speed` named or positional)* | `void` | Spawns validated projectile asset aimed at `target` with `speed` (bounded per-frame spawn cap). |
| `change_state` | `change_state(state_name: StateIdent)` | `void` | Validated at compile time against `state` declarations of the same `entity` (`T34`). |
| `has_item` | `has_item(item_id: string)` | `bool` | Queries persistent game inventory (`T32`, `T46`, `T47`). |
| `give_item` | `give_item(item_id: string)` | `void` | Adds item to persistent game inventory (`T50`). |
| `has_flag` | `has_flag(flag_id: string)` | `bool` | Reads persistent `WorldDocument` boolean flag (`FlagId`). |
| `set_flag` | `set_flag(flag_id: string, value: bool)` | `void` | Updates persistent `WorldDocument` boolean flag (`FlagId`). |
| `destroy` | `destroy(target: EntityRef)` *(`SELF` or `other`)* | `void` | Marks entity instance for deterministic end-of-step removal. |

### 4.3. Deferred / Unsupported Capabilities (Honest Capability Matrix)
Advanced constructs mentioned in long-term roadmap sections (`particle_effect` / `shader_2d` / `afterimage` / `cutscene` / `netplay`) are **NOT part of NGScript 1.0 MVP**. Until a real runtime implementation exists in post-`W7` phases, calling an unimplemented construct **must fail semantic validation as `UnsupportedCapability`** rather than emitting a silent no-op.
