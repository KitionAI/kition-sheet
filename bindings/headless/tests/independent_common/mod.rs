#![allow(dead_code)]
use kition_kit::KitDocument;
use kition_kits::tools::{self, CallOptions, Guard};
use kition_kits::{KitDefinition, KitManager};
use kition_sheet_kit::SheetDocument;
use serde_json::{Value, json};
use std::path::PathBuf;

pub struct Fixture {
    pub(super) kits: KitManager,
    dir: tempfile::TempDir,
}

impl Fixture {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
        let values: Vec<_> = (1..=12).map(|n| json!([format!("row{n}"), n, n * 2, n * 3])).collect();
        doc.execute("range.setValues", json!({"range":"A1","values":values})).unwrap();
        doc.execute("sheet.insert", json!({"name":"Sheet2","before":9})).unwrap();
        doc.execute("sheet.activate", json!({"sheet":"Sheet1"})).unwrap();
        doc.execute("select.set", json!({"range":"C5"})).unwrap();
        std::fs::write(dir.path().join("Book.xlsx"), doc.save(None).unwrap()).unwrap();
        let kit = KitDefinition::from_manifest_text(include_str!("../../../../kit.json")).unwrap();
        let kits = KitManager::new(Some(dir.path().to_path_buf()), vec![(kit, Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-sheet"))))]);
        Self { kits, dir }
    }

    pub fn bytes(&self) -> Vec<u8> {
        std::fs::read(self.dir.path().join("Book.xlsx")).unwrap()
    }

    /// The id an agent names table `name` by, `table:<sheet>:<n>`, as sheet_inspect lists it.
    pub fn table(&self, name: &str) -> String {
        let doc = SheetDocument::open("Book.xlsx", &self.bytes()).unwrap();
        let state = kition_kit::KitDocument::inspect(&doc).unwrap();
        state["workbook"]["sheets"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|sheet| sheet["tables"].as_array().cloned().unwrap_or_default())
            .find(|table| table["name"] == name)
            .and_then(|table| table["id"].as_str().map(str::to_owned))
            .unwrap_or_else(|| panic!("no table {name}"))
    }

    pub fn colleague(&self, steps: &[(&str, Value)]) {
        let mut other = SheetDocument::open("Book.xlsx", &self.bytes()).unwrap();
        for (command, params) in steps {
            other.execute(command, params.clone()).unwrap_or_else(|e| panic!("colleague {command}: {e}"));
        }
        self.write_colleague_bytes(&other.save(None).unwrap());
    }

    pub fn colleague_rewrite(&self, edit: impl FnOnce(&mut kition_sheet_engine::model::Workbook)) {
        let (mut workbook, _) = kition_sheet_engine::io::open_bytes("Book.xlsx", &self.bytes()).unwrap();
        edit(&mut workbook);
        self.write_colleague_bytes(&kition_sheet_engine::io::save_bytes(&workbook, "Book.xlsx").unwrap());
    }

    fn write_colleague_bytes(&self, bytes: &[u8]) {
        std::fs::write(self.dir.path().join("Book.xlsx"), bytes).unwrap();
        let file = std::fs::File::options().write(true).open(self.dir.path().join("Book.xlsx")).unwrap();
        #[allow(clippy::disallowed_methods)] // a native test: the colleague's write is an hour old
        let an_hour_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
        file.set_times(std::fs::FileTimes::new().set_modified(an_hour_ago)).unwrap();
    }

    pub async fn call(&self, action: &str, mut input: Value) -> Result<Value, Value> {
        input["path"] = json!("Book.xlsx");
        match tools::call_as(
            &self.kits,
            &format!("sheet_{action}"),
            &input,
            CallOptions { guard: Guard::Premise, ..CallOptions::default() },
            "c8-reader",
        )
        .await
        .unwrap()
        {
            Ok(output) => Ok(output.output),
            Err(error) => Err(error.structured()),
        }
    }

    /// `sheet_batch` (object-model operations) as the environment (kition-env) sends it, through
    /// `call_as_environment` with the same guard: the kit offers agents no `sheet_batch`, and the
    /// SDK refuses an agent's call of it.
    pub async fn batch(&self, mut input: Value) -> Result<Value, Value> {
        input["path"] = json!("Book.xlsx");
        match tools::call_as_environment(
            &self.kits,
            "sheet_batch",
            &input,
            CallOptions { guard: Guard::Premise, ..CallOptions::default() },
            "c8-reader",
        )
        .await
        .unwrap()
        {
            Ok(output) => Ok(output.output),
            Err(error) => Err(error.structured()),
        }
    }

    pub async fn basis(&self) -> Value {
        self.call("inspect", json!({})).await.unwrap()["revision"].clone()
    }

    /// `command` is the editor's (one way per thing, 2026-12-09): an agent's run of it is unknown
    /// to the agent's catalogue, its answer names `instead` (the command to use) when given, and the
    /// file is as it was.
    pub async fn assert_withheld(&self, command: &str, params: Value, instead: Option<&str>) {
        let basis = self.basis().await;
        let bytes = self.bytes();
        let result = self.run(basis, command, params).await;
        let error = result.as_ref().err().cloned().unwrap_or_else(|| panic!("{command} ran for an agent: {result:?}"));
        assert_eq!(error["error"]["code"], json!("unknown-command"), "{command}: {error}");
        if let Some(instead) = instead {
            let message = error["error"]["message"].as_str().unwrap_or_default();
            assert!(message.contains(&format!("use {instead}")), "{command} is answered without naming {instead}: {message}");
        }
        assert_eq!(self.bytes(), bytes, "a refusal leaves the file as it was");
    }

    pub async fn run(&self, basis: Value, command: &str, params: Value) -> Result<Value, Value> {
        self.call("run", json!({"basis":basis,"steps":[{"command":command,"params":params}]})).await
    }

    pub async fn shutdown(self) {
        self.kits.shutdown().await;
    }
}
