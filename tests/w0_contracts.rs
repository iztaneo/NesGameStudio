use std::fs;
use std::path::PathBuf;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// W0 documental/static contract check.
/// NOTE: This test verifies documentation and architectural contracts for W0 ONLY.
/// It does NOT substitute real lexer/parser tests (T31-T44), which belong to W6.
#[test]
fn test_w0_architecture_and_english_only_contracts_exist_and_are_consistent() {
    let root = repo_root();

    let arch_doc_path = root.join("docs").join("worldgraph-architecture.md");
    let lang_doc_path = root.join("docs").join("ngscript-language.md");
    let master_plan_path = root.join("PLAN_IMPLEMENTACION.md");

    assert!(
        arch_doc_path.exists(),
        "Missing W0 deliverable: {}",
        arch_doc_path.display()
    );
    assert!(
        lang_doc_path.exists(),
        "Missing W0 deliverable: {}",
        lang_doc_path.display()
    );
    assert!(
        master_plan_path.exists(),
        "Missing master plan: {}",
        master_plan_path.display()
    );

    let arch_doc = fs::read_to_string(&arch_doc_path).expect("read worldgraph-architecture.md");
    let lang_doc = fs::read_to_string(&lang_doc_path).expect("read ngscript-language.md");
    let master_plan = fs::read_to_string(&master_plan_path).expect("read PLAN_IMPLEMENTACION.md");

    // 1. WorldGraph architecture must distinguish hierarchy vs navigation, provenance states, and targets.
    for required in [
        "WorldDocument",
        "WorldNode",
        "WorldTransition",
        "LevelDefinition",
        "GameplayProfile",
        "Authored",
        "Observed",
        "Inferred",
        "Unknown",
        "UserConfirmed",
        "PC Native",
        "PROPOSED",
    ] {
        assert!(
            arch_doc.contains(required),
            "worldgraph-architecture.md is missing required contract term: '{required}'"
        );
    }

    // 2. NGScript 1.0 spec must enforce ENGLISH ONLY, list canonical EN keywords,
    //    explicitly forbid Spanish keywords/translators, and mark implementation status as PROPOSED.
    for required in [
        "ENGLISH ONLY",
        "PROPOSED",
        "entity",
        "state",
        "var",
        "every",
        "on_update",
        "on_collision",
        "on_request",
        "transition",
        "return",
        "ngs_scripts_registry.h",
    ] {
        assert!(
            lang_doc.contains(required),
            "ngscript-language.md is missing required term: '{required}'"
        );
    }

    // Ensure no bilingual/translator claim is endorsed.
    let lang_lower = lang_doc.to_lowercase();
    assert!(
        lang_lower.contains("no alias") || lang_lower.contains("sin alias"),
        "ngscript-language.md must explicitly forbid Spanish keyword aliases"
    );
    assert!(
        !lang_lower.contains("translate_ngscript_enabled"),
        "ngscript-language.md must not enable any script translator"
    );

    // 3. Master plan must reference both W0 contract documents and must not retain the active Spanish Boss example header.
    assert!(
        master_plan.contains("docs/worldgraph-architecture.md"),
        "PLAN_IMPLEMENTACION.md must reference docs/worldgraph-architecture.md"
    );
    assert!(
        master_plan.contains("docs/ngscript-language.md"),
        "PLAN_IMPLEMENTACION.md must reference docs/ngscript-language.md"
    );
    assert!(
        !master_plan.contains("entidad JefeAlien (vida = 100"),
        "PLAN_IMPLEMENTACION.md must not retain the old Spanish NGScript canonical example"
    );
}
