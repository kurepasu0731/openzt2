# Classic branch CI

On the personal fork, a push containing `[classic-ci]` starts a Windows AMD64
portable development build. Ordinary commits do not run builds or cancel them.
New fast build requests supersede older fast builds. A push containing
`[classic-full-ci]` instead requests full release optimization and installers;
full builds are not cancelled by fast builds.

Manual workflow dispatch on classic-base-game-support defaults to the same
fast Windows build; enable classic_full for full verification. Other branches
and tags retain their release packaging behavior.

Both classic modes compile all selected regression harnesses and the staff test
target in one Cargo invocation, run every required filter separately, and
fail on nonzero exit status or a filter with no passing tests. The fast
profile uses opt-level 2, 16 codegen units, and no LTO. It creates the usual
portable ZIP with required DLLs, licences, and a ZIP checksum, not MSI/MSIX.
The artifact name is unchanged.

Fast builds have a separate Rust cache including workspace crates. The first
run may be cold; Cargo still validates fingerprints. Check the job summary
and compiler-timings artifact for measurements before comparing warm builds.
Full builds use the release profile and the existing release cache.

To add regression coverage, append a filter in classic_regressions.py; the
runner checks that each filter executes at least one passing test.
