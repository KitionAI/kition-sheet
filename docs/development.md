# Development

How to build Kition Sheet from source, run its tests, take the README's pictures and publish the
kit's package. To use Sheet, start with the [README](../README.md).

## Repository layout

| Path | Contents |
| --- | --- |
| `crates/` | The engine (Rust), in groups: `kdm`, `engine`, `formats`; compiled to WebAssembly for the editor |
| `bindings/` | The engine's two outlets: `wasm` (the in-page editor's engine, behind Kition's `KitDocument` contract) and `headless` (the `kition-sheet` program for Kition's agent and the `kition` command line) |
| `web/` | The kit's editor (React, on kition-sdk's `@kition/sdk/editor`) |
| `agent/` | The agent guide and checks (KHP) |
| `conformance/` | The sample workbooks the conformance checks open (KHP); `basic.ksheet` is the kit's save of `basic.xlsx`, written by `KITION_SHEET_BLESS=1 cargo test -p kition-sheet-kit --test conformance_fixture` |
| `kit.json` | The kit manifest (KHP) |
| `features.yaml`, `cases/` | The feature catalogue and its cases ([quality.md](quality.md)) |
| `docs/` | Documents: entry documents at the first level, parity documents in `docs/parity/`, feature documents in `docs/features/` |
| `assets/readme/` | The README's pictures |
| `tools/` | The repository's own tools: `tools/xtask` (`cargo xtask`) |

## What comes from where

Nothing is read, disassembled or copied from another vendor's spreadsheet application or its
office suite's bundle, and no files it produced are committed. No GPL, AGPL or LGPL code is
copied. Function behaviour comes from public documentation. What may be added as an asset is in
[attribution.md](attribution.md).

No large binary fixtures are committed: tests build their workbooks in code. The real-file tests
read a local corpus that `KITION_SHEET_CORPUS` names and are skipped when it is unset.

## Build and test

```sh
cargo test --workspace
cargo build --release -p kition-sheet                  # the headless kit: target/release/kition-sheet
cd web && pnpm install && pnpm engine && pnpm test:flow
```

`pnpm engine` builds `bindings/wasm` into `web/public/engine` and copies fonts from a
[kition-fonts](https://github.com/KitionAI/kition-fonts) checkout next to this repository (or the
one `KITION_FONTS_DIR` names). `pnpm dev` serves `dev.html`, which hosts the editor the way Kition
does; `web/package.json` lists the other browser tests (`test:gate-*`, `test:chart`,
`test:export`, …).

Shipped code never panics: each crate root denies `unwrap`, `expect`, `panic!` and the like
outside tests ([architecture.md](architecture.md), Never crash).

On your machine, run only the fast checks: `cargo fmt --all -- --check`, `cargo check -p
<touched crates> --all-targets`, `cargo xtask wasm` and `pnpm typecheck` in `web/`. The check every
change passes is the kit's CI run on GitHub (`.github/workflows/ci.yml`): clippy, `cargo test
--workspace`, `cargo xtask ci` (the kit's own checks) and every `test:*` script of `web/`
([quality.md](quality.md)); a change is done when the CI run of HEAD passes and HEAD is on
`origin/main`. `cargo xtask --help` lists the other tasks. `cargo xtask parity` regenerates
[parity/parity-checklist.md](parity/parity-checklist.md).

### The headless kit for an agent

`kition mcp`, a command of `kition` (the Kition SDK's command line, `npm install -g @kition/cli`),
serves `kition-sheet` as MCP tools (`sheet_inspect`, `sheet_run`, `sheet_check`, …) on a folder of
workbooks, for any MCP client. `--kit` names a build of your own instead of the kit store's; it
finds `kit.json` above the executable:

```sh
cargo build --release -p kition-sheet
kition mcp --workspace <folder> --kit target/release/kition-sheet
```

[agent/guide.md](../agent/guide.md) is the guide a model reads first; kition-sdk's
[agent guide](https://github.com/KitionAI/kition-sdk/blob/main/docs/sdk/agent.md) covers the
server's options.

### The editor's dependencies

By default `pnpm install` in `web/` installs kition-sdk's `@kition/sdk` and Kition Tessera's
`@kition/tessera` from npm, at the versions the committed `web/pnpm-lock.yaml` pins, so the editor
needs no other checkout. To develop against local checkouts instead, run `pnpm install` in the
kition-sdk and kition-tessera checkouts next to this repository (or the ones `KITION_SDK` and
`KITION_TESSERA` name) and build the two packages (`pnpm build` in kition-sdk's `packages/sdk` and
kition-tessera's `packages`: their exports are the built `dist/`), then run
`KITION_LINK=1 pnpm install` in `web/`: `web/.pnpmfile.cjs` links them. The linked install
rewrites `web/pnpm-lock.yaml`; do not commit a lockfile changed that way.

After rebuilding the engine with `pnpm --dir web engine`, run `pnpm --dir web test:comments`
for file comments and `pnpm --dir web test:host-review` for host-managed threads in Chromium
and WebKit. The latter uses a linked SDK as installed. With the published SDK 0.2.2 it
fetches and builds a pinned revision of [kition-sdk#8](https://github.com/KitionAI/kition-sdk/pull/8)
in a temporary directory. The editor's dependencies and lockfile stay unchanged.

## Take the README pictures

[`web/scripts/readme-shots.mjs`](../web/scripts/readme-shots.mjs) takes the editor pictures in
`assets/readme/` with kition-sdk's shared runner (`tools/readme-shots/` there): the development
host in Classic mode, light theme, English, 1440 × 900 at device scale 2, on the kition-showcase
samples `cafe-chain-quarterly-rollup`, `number-format-gallery`, `filtered-sales-orders` and
`warehouse-inventory-table`. It needs kition-sdk and kition-showcase checkouts next to this
repository (or `KITION_SDK` and `KITION_SHOWCASE`), the engine in `web/public/` (`pnpm engine`),
and no HTTP proxy set:

```sh
cd web
node scripts/readme-shots.mjs                 # every picture, or name some: hero filter
cd ../assets/readme
pngquant --quality 70-90 --force --ext .png hero.png formulas.png number-formats.png filter.png table-styles.png
```

Each picture stays under 400 KB. The `made-*.png` pictures are copies of kition-showcase samples'
`thumb.png`. Every file in `assets/readme/` has a row in [attribution.md](attribution.md)
(`cargo xtask assets`).

## Publish

The kit is published on npm as `@kition/sheet` (the editor package: the `sheet-ui/` folder with
the editor, the engine and the fonts) and `@kition/sheet-<platform>` (`kit.json` and the headless
`kition-sheet` executable, for darwin-arm64, darwin-x64, linux-arm64, linux-x64 and win32-x64), as
kition-sdk's `tools/kit-npm.mjs` names them.
They are built on GitHub, never on a developer machine: the Package workflow
(`.github/workflows/package.yml`, which calls Kition's reusable `kit-package.yml`) builds the
commit it is started on, with `gh workflow run package.yml -R KitionAI/kition-sheet`, and
publishes the packages npm lacks for the `version` in `kit.json`. A version is published once: bump
`version` in `kit.json` to publish a change. Releasing is a maintainer's step.
