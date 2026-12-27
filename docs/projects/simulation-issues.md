No, there are a few others. I'll check each against the source first, so the list is accurate enough to hand over.

The seed bug reproduces outright: seeds 1 and 2 give the same picture. Now the exact error texts for the compile failures, and the depth limit.

`src/sim/custom.rs:312` builds its own Rhai engine without raising the depth limit. That would explain why only my agent models failed, so I'll test exactly that.

`generate` doesn't compile the model, so that test proved nothing. I'll rerun it through `export`.

No. I re-tested everything I'd run into, on the 22 December build (commit `899a45f`). That leaves three bugs and a few smaller things.

**Bugs**

1. **Colourings only receive 16 parameters.** Anything past the 16th reads as 0, with no error.
   - **Where:** `src/sim/renderer.rs`, around line 2630. Both the single colouring and the colour-layer stack do `resize(16, 0.0)`, which cuts the list. Models get 128.
   - **Fix:** raise the limit, or refuse to compile. The silence is the worst part.

2. **Nearby seeds can give identical agent runs.** With 64 agents, seeds 1 and 2 give the same picture pixel for pixel, while 1 and 1,000,001 differ.
   - **Where:** `agent_rand` in `src/sim/assembler.rs`, line 675. It starts from `i ^ params.seed_lo`, so a small seed change only renumbers the agents.
   - **Fix:** hash the seed before mixing in the index, e.g. `sim_pcg(sim_pcg(params.seed_lo) + i)`.

3. **Adding agents to a model lowers its expression limit.** A 15-term sum fails with "Expression exceeds maximum complexity" once the script has `agent_count`. The same model without agents compiles with 65 terms.
   - **Where:** `cpu_engine()` in `src/sim/custom.rs`, line 312. It never calls `set_max_expr_depths`, though the main parser sets 2048. The limit applies to the whole script, not just `agent_count`.
   - **Fix:** set the same limit there. I tested a debug build; a release build's default should be higher, but it is still a limit.

**Smaller things**

4. **`deposit` only works one helper deep.** If the agent step calls a helper that calls another helper containing `if … { deposit(…); }`, it fails with "each arm ends with its value". That message doesn't point to the cause.
5. **`read_at` isn't available in colourings.** The error is clear, and `read(x - ctx.cell.re, y - ctx.cell.im)` works instead. Allowing it would make lookup-style colourings simpler.
6. **`generate` succeeds on a model that doesn't compile.** The error only appears at `export`. Checking at `generate`, or at least warning, would catch it sooner.

`log` being base 10 also caught me out, but it's documented, so it isn't a bug.

I'd fix 1 and 2 first, because both give wrong pictures without any warning. The others at least stop with an error. I haven't changed anything in the repo.


One more we found:
For the FAE session: a large literal table inside a Simulation model is very slow to compile. About 4,700 numbers took over a minute here; packing them down to about 480 took two seconds.