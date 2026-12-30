# Local resource inputs

The modern build does not need the Windows source archive or any external source directory. Only the selected visual/data resources under `local-original/` are needed at runtime. This is a historical directory name used by saved session manifests. Numeric resource IDs and the clock/palette tables retain their historical filenames but contain data only. No original C source, executable assembly, or original native objects are part of the current checkout or build.

Refer to [Rust-only implementation](rust-only.md) for details and build instructions. The original artwork remains third-party material; its inclusion does not establish a redistribution license. The user's separate extracted archive is outside this project and has not been deleted or altered.
