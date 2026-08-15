# Third-party notices and prototype review

This repository's source code and original icon are MIT-licensed. Rust
dependencies retain their own licenses as recorded in `Cargo.lock` and their
upstream packages.

Key direct dependencies:

- Tauri Programme `tray-icon` and `muda`: MIT OR Apache-2.0.
- Tauri Programme `tao`: Apache-2.0.
- `reqwest`, `sysinfo`, `rfd`, `serde`, and other crates: see each crate's
  package metadata and license files.

Reviewed but not copied or redistributed:

- [Custom Command Menu](https://github.com/StorageB/custom-command-menu) is
  GPL-3.0. The installed GNOME prototype demonstrated menu interactions only.
  No extension source, schemas, translations, or artwork are included here.
- [DeepSeek Harness](https://github.com/deepseek-ai/deepseek-harness) declares
  an MIT license. This companion communicates with its local HTTP service and
  invokes a user-configured command; it does not bundle Harness source.
- The installed DeepSeek Harness favicon was reviewed as a possible prototype
  asset but is not included or adapted. The repository uses original generic
  artwork because a separate brand-asset/trademark grant was not confirmed.

DeepSeek and DeepSeek Harness names and marks belong to their respective
owners. Their descriptive use here does not imply endorsement.
