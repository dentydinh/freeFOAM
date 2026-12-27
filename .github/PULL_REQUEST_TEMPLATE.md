## Summary

Describe the change, root cause (if fixing a bug), and technical scope.

Closes #

## Type of Change

- [ ] Bug fix
- [ ] New feature
- [ ] Refactor / cleanup
- [ ] CAD Engine (`src/engine/cad/`)
- [ ] OpenFOAM / Compute (`src/studio/client/`, `src/engine/compute/`)
- [ ] Protocol / FlatBuffers (`src/protocol/`)
- [ ] Documentation / CI

## Affected Modules

- [ ] `src/studio/client` (`freeFOAMStudio.exe`)
- [ ] `src/studio/uikit` (`freeFOAMUiKit.dll`)
- [ ] `src/studio/gpu` (`freeFOAMGpu.dll`)
- [ ] `src/studio/protocol` (`freeFOAMProtocol.dll`)
- [ ] `src/engine` (`freeFOAMEngine.exe` / C++20 DLLs)
- [ ] `assets` / `scripts`

## Mandatory Checklist

- [ ] 100% `camelCase` identifiers & filenames (outside external trait signatures)
- [ ] Zero code comments (`//`, `/* */`, `#` in Python) and zero inline `#[cfg(test)]` in `src/`
- [ ] Zero JSON & zero `#[serde(...)]` alias/rename/default attributes (FlatBuffers only)
- [ ] UI uses `freeFOAMUiKit` / `DialogShell` primitives and theme tokens (no raw RGB in `src/studio/client/`)
- [ ] C++ changes use native SMLib APIs, strict RAII (`std::unique_ptr`, no raw `delete`), and atomic clone-then-commit
- [ ] No private paths, local IPs, credentials, or large build artifacts committed
- [ ] `python scripts/audit_ui_gate.py` returns `PASS 100%`
- [ ] `cargo check --workspace --all-targets` passes with 0 errors and 0 warnings

## Verification & Screenshots

Paste command output or attach screenshots / recordings demonstrating the change.
