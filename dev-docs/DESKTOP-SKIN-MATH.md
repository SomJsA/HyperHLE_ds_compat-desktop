# Guarded host skinning

The desktop experiment supports Linux x86-64 and macOS ARM64. The R8.2.float desktop launcher requests host mode unless the user sets TOUCHHLE_DS_SKIN_MATH. Set it to off to bypass the hooks. The runtime alone defaults to off. A fresh process can select `TOUCHHLE_DS_SKIN_MATH=shadow` to compare against the original routines or `TOUCHHLE_DS_SKIN_MATH=host` to test acceleration. Unknown values leave the hooks off. The code checks the game identifier, the two 1.3.34 function fingerprints and the shared array accessor before arming either hook. All changes stay in process memory.

## What the counters mean

Position and normal calculations each need 64 successful original comparisons. Each comparison checks every output byte and the guest FPSCR. After 255 successful host writes for one function its next eligible call must compare again. A forced fallback or unsupported input leaves this comparison pending. Any discrepancy keeps the original output and disables host replacement for the process. `TOUCHHLE_DS_SKIN_MATH_FORCE_FALLBACK_EVERY=17` can exercise the original path during diagnosis.

Inputs are bounded byte views, used synchronously on the owning thread. Palette indices are checked before native memory access. Padded normal arrays with a nonzero first vertex, aliased destinations, unsupported inputs and exceptional results use the original routine. The separate output buffer can be reused. A complete, revalidated destination is required for a write. The final return uses the original LR and preserves SP and callee-saved registers.

The kernel preserves the host floating-point environment, uses separate multiply and add operations, and propagates guest inexact status (IXC). The remaining exceptional conditions force fallback. The original comparisons check the complete resulting FPSCR including preexisting flags.

## Verification

Run `python3 tools/tests/check_skin_vectors.py` on Apple Silicon or Linux x86-64 to exercise the checked kernel, bounds and policy without game data. This is a component check. It does not execute the original game, test a physical phone or measure frame rate.

In each on-device trial, use the same build, save, route and graphics settings. Confirm both entries have enough real comparisons, `mismatches=[0, 0]`, and host calls for each eligible function before using timing results. Verify the fallback counts with forced fallback in a separate process. Keep frame dumps and additional tracing off during timing. Compare baseline and candidate in alternating order and record frame intervals, temperature, graphics, movement, scene transitions and audio. Capture and handler times include dispatch and scheduling. They cannot be added to other nested measurements.
