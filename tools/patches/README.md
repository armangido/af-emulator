# Client diagnostics and launch helpers

This folder contains tools for checking the client files and performing the supported TCLS/TGame compatibility steps.

- `diagnose_tcls_apclient.py` checks the local TCLS and APClient setup.
- `patch_tcls_apclient_raw_pem.py` applies the known TCLS compatibility patch when its input matches the supported build.
- `patch_tcls_suspended_launch.py` coordinates the safe manual TCLS-to-TGame handoff.
- `patch_tgame_datetime.py` and `tgame_binary.py` support the verified TGame compatibility workflow.
- `launch_preflight_gate.py` enforces the local launch gate.

`tgame_binary.py --apply` (setup step 5 in the [main README](../../README.md)) verifies the datetime patch site, saves an exact `TGame.exe.bak`, and applies a position-independent permanent patch. It uses a safe mapped executable-section code cave when available; if none exists, it adds a small `.afdt` executable section only when the PE headers have a free section-header slot. The installed image is then verified. Unknown signatures, conflicting backups, invalid PE layout, or insufficient header space stop the patch without replacing TGame. When using the suspended-launch helper, do not also run the datetime patch separately.
