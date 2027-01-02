# Tiered compilation plan (v1.3.9)

Scope (owner, 2027-01-01): tiered compilation for Sono-GCC and the web
WebAssembly compiler, with a fallback so a compiler failure does not end a
render. Both compilers stay experimental and off by default. The Testing VM stays
the reference; it is not optimized. v1.3.9 is published only after this work, the
Testing VM audit and the production changes that follow it are merged and
validated.

## Status

The Testing VM audit and the production changes that followed it are on `dev`,
ahead of further compiler work. The measurements below predate them; step 6
compares against that newer source instead.

- Step 1: done. Compile errors and panics fall back to the interpreter.
  `render-video --vm sono-gcc` renders in a child process that is restarted on
  the interpreter if it crashes. The desktop app, whose exports run in its own
  process, turns Sono-GCC off for an engine after closing unexpectedly. A hang
  is not detected, and headless job exports are not supervised.
- Step 2: done. A render that compiles on demand starts on the interpreter and
  switches between frames once the program is ready; a session waiting for
  background precompilation switches the same way. Performance benchmark samples
  whose graph is not yet cached therefore time a mix of both.
- Step 4: the browser already compiled on a worker while the interpreter
  rendered. A trap now replaces the renderer with the setting off. Browser
  compile and frame times have not been measured.
- Step 3: measured and not built. For the Next SEKAI engine the 13
  per-frame update callbacks hold 62% of the compiled operations and compile in
  about 3.8 s against 6.9 s for all 48 (busy PC, three runs each). Compiling
  them first would not repay compiling twice, since rendering already proceeds
  meanwhile.
- Step 5: not attempted.
- Step 6: done, below.

## Final timing

One Windows PC, 640 x 360, 60 s renders, median of five alternating runs.
"Before" is `c792cd48`, which compiled before the first frame; "after" is
`cca7349a`. Frames were identical across both and the interpreter on all six
charts. Interpreter times did not move.

| Chart | Whole render, before to after (s) | Interpreter (s) | Chart logic p99, before to after (ms) |
| --- | --- | --- | --- |
| DisplayHolic | 10.57 to 9.22 | 8.11 | 6.5 to 13.9 |
| bike | 12.24 to 11.25 | 12.58 | 15.7 to 16.6 |
| exorcist | 10.04 to 9.05 | 8.61 | 5.5 to 8.6 |
| Signal | 8.84 to 7.26 | 6.23 | 2.4 to 5.7 |
| DisplayHolic, notes x10 | 31.53 to 31.76 | 34.86 | 53.9 to 53.4 |
| Horizon engine | 4.01 to 4.10 | 3.92 | 0.45 to 0.53 |

The higher p99 comes from the compiler sharing the processor with the render
while it works, which for these short renders is much of the run: per-frame
times on DisplayHolic drop below the interpreter's only after the switch. The
first frame now appears after about 1.3 s there (1.07 s interpreted) instead of
after 3 s of compiling plus 0.5 s. The step 2 gate, a first frame no slower than
interpreted, is therefore not met.

## Initial measurements

One Windows PC, 640 x 360, 60 s renders, two runs each, source `698b2866`.
"Mean" and "p99" are chart logic time per frame.

| Chart | Interpreter mean / p99 (ms) | Sono-GCC mean / p99 (ms) |
| --- | --- | --- |
| DisplayHolic | 3.4 / 5.7 | 3.1 / 5.6 to 8.8 |
| bike | 9.2 / 28.6 | 5.3 / 16.2 |
| exorcist | 4.2 / 9.0 | 2.7 / 4.6 |
| Signal | 2.0 / 3.5 | 1.5 / 2.5 |
| DisplayHolic, notes x10 | 32.5 / 63 | 26.5 / 56 |
| Horizon engine | 0.32 / 0.54 | 0.28 / 0.50 |

Frames were identical in all six cases. Compiling takes about 3 s for the Next
SEKAI engine (about 2.3 s of it in Cranelift), 3.6 s for Next RUSH and 0.05 s for
Horizon. On DisplayHolic a 60 s render saves less than the compile costs.

| Cranelift setting | Compile (s) | bike mean (ms) |
| --- | --- | --- |
| optimize for speed (current) | 2.3 | 5.3 to 5.6 |
| no optimization | 2.1 to 2.3 | 5.6 |
| no optimization, single-pass registers | 3.2 | 7.6 to 8.1 |

The x10 chart varied from 26 to 33 ms between identical runs, so gates below need
at least five runs on a quiet PC.

Not yet measured: the web compiler's speed and compile time, and how chart logic
time splits between calls, memory access and host work.

## Design

Ideas taken from V8 and LLVM, limited to what the measurements support:

- **Compile lazily and in the background** (V8). Start on the interpreter and
  switch each callback to compiled code when it is ready.
- **Order by hotness** (V8 tier-up). Compile the callbacks that cost most first,
  and leave run-once or never-run callbacks interpreted.
- **Switch only between callbacks.** No switching inside a running loop.
- **Optimize a few hot callbacks harder** (LLVM's inlining and repeated-work
  removal), only if a prototype shows it pays.

There is no separate quick native tier: Cranelift without optimization is barely
faster to compile. Tiers are therefore **T0** interpreter, **T1** background
compiled code, **T2** inlined hot callbacks (conditional). In the browser the
browser already tiers WebAssembly itself, so the page provides T0 and T1.

## Never ending a render

| Failure | Handling |
| --- | --- |
| Compile error or panic | Stay on the interpreter and say so |
| Compiled callback reports an error | Same result or error as the interpreter |
| Native crash or hang during export | Export runs in a child process; restart it interpreted |
| Native crash in desktop preview | Marker file; compiled mode stays off for that engine at next start |
| WebAssembly trap in the browser | Rebuild the renderer interpreted |

A native crash cannot be recovered inside the process that crashed. None of this
detects wrong pictures; differential tests and frame comparison do.

## Steps and gates

Each step lands on `dev` separately and must keep frames identical to the
interpreter on the six cases above.

1. **Fallback.** Force a compile failure, a panic and a child crash in tests.
2. **Background T1 for Sono-GCC.** First frame no slower than interpreted; tests
   force the switch at different points.
3. **Hot-first, per callback.** Less compile time before the hot callbacks are
   compiled, with steady speed not worse.
4. **Web baseline, then background T1 in the browser.** No new interface stalls.
5. **T2 prototype.** Hand-inline the costliest callback. Continue only if that
   callback is at least twice as fast.
6. **Measure and report** all six cases, mean and p99, against `c792cd48`.

## References

- [Liftoff, V8's baseline WebAssembly compiler](https://v8.dev/blog/liftoff)
- [V8 WebAssembly compilation pipeline](https://v8.dev/docs/wasm-compilation-pipeline)
