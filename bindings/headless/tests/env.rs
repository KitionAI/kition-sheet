//! Public SDK environment sampling, traversal and identity-bound replay.
#![recursion_limit = "256"]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use kition_env::{EnvKit, read_snapshot};
use kition_kit::{KitDocument, session::model::Exchange};
use kition_sheet_kit::SheetDocument;
use serde_json::json;

#[tokio::test(flavor = "multi_thread")]
async fn image_creation_sampling_honors_container_sample_false() {
    use kition_kit::session::model::KdmStatePort;
    let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    doc.execute("name.define", json!({"name":"Rate","refersTo":"0.2"})).unwrap();
    assert_eq!(doc.model_schema().types["Sheet"].fields["images"].sample, Some(false));
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("Book.xlsx"), doc.save(None).unwrap()).unwrap();
    let refused = Exchange::new()
        .batch(&mut doc, &json!({"ops":[{"op":"create","type":"Image","in":"sheet:1.images","at":0,"fields":{}}]}), false)
        .unwrap_err();
    assert!(refused.message.contains("content bytes"), "{refused:?}");
    let definition = Box::leak(Box::new(kition_kits::KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap()));
    let kit = EnvKit::new(definition, Some(env!("CARGO_BIN_EXE_kition-sheet").into()));
    let generated = kition_env::generate(
        &kit,
        directory.path(),
        &kition_env::GenerateOptions {
            seed: 7,
            count: 64,
            attempts: 1,
            inverse_share: 0.0,
            kinds: Some(vec!["create".into()]),
            vocabulary: Some(vec!["Candidate".into()]),
        },
    )
    .await
    .unwrap();
    let refusals = generated
        .tasks
        .iter()
        .flat_map(|task| &task.resampled)
        .chain(generated.given_up.iter().flat_map(|giveup| giveup["resampled"].as_array().into_iter().flatten()))
        .filter(|attempt| attempt["reason"] == "refused")
        .count();
    assert_eq!(refusals, 0, "sample:false images must never become invalid creation candidates: {generated:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn env_snapshots_traverse_owning_maps() {
    let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    doc.execute("cell.set", json!({"cell":"B7","input":"7"})).unwrap();
    let cell = Exchange::new().batch(&mut doc, &json!({"load":[{"target":"cell:1!B7"}]}), true).unwrap();
    assert_eq!(cell["loaded"][0]["type"], "Cell");
    let definition = Box::leak(Box::new(kition_kits::KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap()));
    let kit = EnvKit::new(definition, Some(env!("CARGO_BIN_EXE_kition-sheet").into()));
    let snapshot = read_snapshot(&kit, "Book.xlsx", &doc.save(None).unwrap()).await.unwrap();
    assert!(snapshot.ids().contains(&"sheet:1".to_owned()));
    assert!(snapshot.ids().contains(&"cell:1!B7".to_owned()), "{:?}", snapshot.ids());
}

/// A created identity binds on replay through `sheet_run` (the one way an agent edits a workbook;
/// `sheet_batch` is not offered): the task's setup makes the object in a step named `as`, the
/// recorded id is bound to that name, and a later step that names the recorded id acts on the
/// object the replay made, whose id differs.
#[tokio::test(flavor = "multi_thread")]
async fn environment_replay_binds_created_identities() {
    let first = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    let bytes = first.save(None).unwrap();
    let definition = Box::leak(Box::new(kition_kits::KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap()));
    let kit = EnvKit::new(definition, Some(env!("CARGO_BIN_EXE_kition-sheet").into()));
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("Book.xlsx"), bytes).unwrap();
    let task =
        |instruction: &str, setup: Option<Vec<serde_json::Value>>, solution: Vec<serde_json::Value>, ground_truth, bindings| kition_env::Task {
            id: "identity-replay".into(),
            kit: "kit.sheet".into(),
            file: "Book.xlsx".into(),
            seed: 7,
            index: 0,
            kind: "create".into(),
            instruction: instruction.into(),
            ground_truth,
            inverse: setup.is_some(),
            setup,
            solution,
            bindings,
            resampled: vec![],
        };
    let shape = json!({"kind":"shape","geometry":{"preset":"rect"},"frame":{"x":20,"y":20,"width":80,"height":40}});
    let mut env = kition_env::Environment::new(kit, directory.path());
    // The recording: an episode on the same workbook that made another shape first, so the shape
    // it named `card` has an id that a replay on the workbook as it starts does not give.
    let empty = json!({"created":[],"changed":[],"moved":[],"deleted":[]});
    env.reset(&task("Add two shapes", None, vec![], empty, Default::default())).await.unwrap();
    let recorded = env
        .step(
            "sheet_run",
            json!({"path":"Book.xlsx","steps":[{"command":"drawing.insert","params":shape},{"command":"drawing.insert","params":shape,"as":"card"}]}),
        )
        .await
        .unwrap();
    assert!(recorded.result.get("error").is_none(), "{recorded:?}");
    let original = recorded.result["completed"][1]["id"].as_str().unwrap_or_else(|| panic!("{recorded:?}")).to_owned();
    let setup = vec![json!({"command":"drawing.insert","params":shape,"as":"card"})];
    let inverse = vec![json!({"command":"drawing.delete","params":{"ids":[original]}})];
    let task = task(
        "Delete the shape",
        Some(setup),
        inverse.clone(),
        json!({"created":[],"changed":[],"moved":[],"deleted":[{"id":original,"type":"Shape"}]}),
        [(original.clone(), "card".to_owned())].into_iter().collect(),
    );
    let observation = env.reset(&task).await.unwrap();
    assert_ne!(observation.id_map[&original], original);
    let step = env.step("sheet_run", json!({"path":"Book.xlsx","steps":inverse})).await.unwrap();
    assert!(step.result.get("error").is_none(), "{step:?}");
    assert_eq!(step.arguments["steps"][0]["params"]["ids"][0], observation.id_map[&original]);
    let (replay, _) = kition_sheet_engine::io::open_bytes("Book.xlsx", &std::fs::read(observation.workspace.join("Book.xlsx")).unwrap()).unwrap();
    assert!(replay.sheets.iter().all(|sheet| sheet.shapes.is_empty()), "the shape the replay made is deleted");
    env.close().await;
}
