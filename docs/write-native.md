# Windows Write native text/search component

The native Rust engine supplies bounded text editing and case/whole-word search with ? wildcards and escaped control tokens such as ^t, ^p, ^w, ^?. Replacement translates tab and paragraph tokens and can replace matches in the scratch document. Original menu and Find/Change dialog resources are retained. The bounded WRI reader accepts verified 0xbe31 headers, checks the character-stream range and never activates embedded objects. Output is new plain text only; input and pre-existing output are not overwritten. Full original pagination, rich formatting, OLE, print and WRI save are not implemented.

```sh
cargo build --locked --release --no-default-features --features original-write --bin write-native
target/release/write-native --proof
xvfb-run -a target/release/write-native local-original/apps/write --smoke
target/release/write-native local-original/apps/write --input /path/to/input.txt --out /path/to/new-output.txt
```

The text viewport reflows at the current width; cursor navigation, scrolling, and pointer hit-testing share the actual wrapped line map.
