# Unity Tools

`unity-package-explorer` browses packages; `unity-project-cleaner` discovers projects and reviews cleanup candidates. Both use `unity-ui` for theme palettes, safety tones and the custom window titlebar.

"Clean Selected" first opens a Review Clean screen that lists every item that will be deleted, its project, path, safety tier and size; cleaning starts only after you confirm there (Enter confirms, Esc cancels). The cleaner then removes the selected caches, build outputs, IDE files and unused packages to the Recycle Bin or permanently. There is no dry run, no backups, and `manifest.json` is never edited. Projects that are open in Unity are cleaned too (they are only marked with an informational badge). A running clean can be cancelled from the Clean button or with Esc: the current item finishes or is reported as partially deleted, and items not started yet are left untouched.

Run `cargo run -p unity-package-explorer` or `cargo run -p unity-project-cleaner`. To capture the cleaner with synthetic projects only: `cargo run -p unity-project-cleaner --features qa --example project-cleaner-capture -- --demo - output.png`.
