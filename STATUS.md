# Status of Rubrix Launcher

## Works today

- A portable Windows player. [Instructions](README.md) and [design](docs/design.md). Local files, folders, direct links, signing information, library search, updates, offline play, hosting, discovery, downloads and storage controls.
- `delivery` runs without graphics. The console program starts an independent authority. Both clients use the same receipt, runtime selection and transfer code. `tour` drives real egui controls and captures offscreen frames. `tests/distribution.py` exercises separate player folders.
- See `workspace/handbook/phases/phase-7.md` for evidence.

## In progress

The first Windows developer preview includes pinned standalone builds and CI. The Windows review bundle installed Tideball and rejoined a loopback host without fetching any cached game bodies. Run `python prepare.py --check` from a fresh clone.

The owner reviewed installation, download and runtime loading on 24 December 2026. See [trust boundaries](docs/design.md#review).

## Next

Two physical Windows PCs and a human session including Explorer, invitations, input, accessibility and sound.

## Known problems

Unsigned binaries. IPv4 only. No account or identity directory. Windows isolation only. Screen readers are not connected. No native updates from games or hosts. The engine's earlier limitations still apply.

Standalone builds preserve development line tables for game diagnostics and apply the same dependency profile to nested Cargo runs. The standalone formatter checks all local workspace members without following other repositories’ test dependencies.
