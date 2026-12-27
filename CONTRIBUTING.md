# Contributing to freeFOAM Studio

Thank you for contributing. Please follow these repository conventions before submitting a pull request:

1. **Naming**: Use `camelCase` for user-authored filenames, functions, variables, and struct/enum fields (outside external trait signatures).
2. **Serialization**: Use Google FlatBuffers (`src/protocol/*.fbs`) for binary RPC, assets, and project persistence. Do not introduce JSON or `#[serde(...)]` alias/default/rename attributes.
3. **Code Hygiene**: Keep source files free of inline comments (`//`, `/* */`, `#` in Python) and avoid inline `#[cfg(test)]` blocks inside `src/`.
4. **UI Reuse**: Build dialogs and panels with `freeFOAMUiKit` and `DialogShell` primitives and theme tokens (no raw hardcoded RGB colors in `src/studio/client/`).
5. **C++ Engine**: Prefer native NVIDIA SMLib v1.0.2 APIs, strict RAII (`std::unique_ptr`, no raw `delete`), and atomic clone-then-commit updates.
6. **Safety**: Avoid committing local paths, private IPs, credentials, build artifacts, or large binaries.

## Branch & PR Workflow

- **Feedback / Bug Reports / Ideas (no fork needed)**: open an [Issue](https://github.com/dentydinh/freeFOAM/issues/new/choose) or start a thread in [Discussions](https://github.com/dentydinh/freeFOAM/discussions).
- **Code Contributions**: target pull requests at the `dev` branch (`main` tracks verified releases). All PRs require maintainer review (`@dentydinh`).

## Verification

Before opening a PR, run:
```powershell
cargo check --workspace -j 8
python scripts/audit_ui_gate.py
```
If modifying `src/engine/`, rebuild with CMake and verify against the SMLib functional gate.
