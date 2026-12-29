<important if="you are reading or writing anything under `docs/`">
- `docs/` is a klevar wiki.
- Page types: `Device`, `Interface`, `Format`, `Tool`.
- Write pages in Japanese, and keep the kinds of evidence apart as `docs/index.md` defines them.
- Never put recordings, raw sectors, recording times, device IDs, Bluetooth addresses, or private notes in a page.
</important>

<important if="you are working on anything that depends on how the Pendant behaves">
- Consult the wiki first with the `klevar-query` skill.
- Record new findings in the wiki in the same change with the `klevar-ingest` skill, including those that overturn a page or settle one of its 未解決 questions.
</important>

## Design specification

`.ael/` records the design in [AEL](https://ael.sh/): component boundaries, invariants, and decisions with their rejected alternatives. Run the tools through `mise exec --`.

- Before editing a file, read `ael --no-daemon contract <file>`. It also works for files that do not exist yet.
- After editing, run `ael --no-daemon check --strict` and `cargo test`. AEL checks that bound tests exist and are unchanged, not that they pass.
- Before implementing new behavior, write its specification in `.ael/`: the component and what it needs, its operations, its invariants, and the test that will verify each. Then implement it and run `ael --no-daemon pin`.
- Never loosen `.ael/` or a bound test to make a check pass, and never run `ael pin` to silence a `drift` error. Fix the code; if the design itself has to change, ask the user first.
- Record only decisions and rejected alternatives that have a source, such as a commit message or a pull request.
- Changing a committed `.ael/` makes `ael check` exit 3. Once the user has approved the change, check it with `--allow-spec-edit`.
