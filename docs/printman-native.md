# Print Manager: local scratch queue milestone

Builds the unchanged original `JobAndPortFromLine` and `SpoolerCommand`
from an authorized, locally supplied `SPOOLUSR.C` (standalone/non-admin
configuration). Native pointer and handle declarations are limited to the
used host ABI. The original function bodies are extracted unchanged; all
persistent source code in this repository is independent new code.

This X11 window loads the original menu, title, button labels and queue-status
strings from the user's original SPOOLER.RC at runtime. Menu/selection,
pause/resume, deleting waiting jobs, aborting current jobs, priority, alert,
time/size, refresh, and exit commands invoke the actual compiled original
logic against a Rust-owned in-memory scratch queue with two synthetic jobs.
The delete action needs a second click to confirm in the scratch UI.
Unsupported network, printer setup, extension and help operations are
disabled; the original admin/network queue and real spooler aren't ported.
No file, actual document, printer, CUPS or system configuration is touched.
Aborting the current job marks the scratch port's EOF state; the original
later asynchronous deletion path is not implemented.

## Build

Use x86-64 Linux with Python, GCC, Rust. SOURCE is the local Print Manager
source folder; PRIVATE_BUILD is a directory outside this Git checkout.

```sh
python3 tools/prepare-printman.py "$SOURCE" "$PRIVATE_BUILD"
CARGO_TARGET_DIR="$PRIVATE_BUILD/target" \
 RUSTFLAGS="-C link-arg=$PRIVATE_BUILD/printman-local.o" \
 cargo build --locked --release --features original-printman --bin printman-native
"$PRIVATE_BUILD/target/release/printman-native" "$SOURCE/SPOOLER.H" \
 "$SOURCE/SPOOLIDS.H" "$SOURCE/messages/usa/SPOOLER.RC"
```

## Verification

```sh
"$PRIVATE_BUILD/target/release/printman-native" --proof
xvfb-run -a -s "-screen 0 800x600x24 -nolisten tcp" \
 "$PRIVATE_BUILD/target/release/printman-native" "$SOURCE/SPOOLER.H" \
 "$SOURCE/SPOOLIDS.H" "$SOURCE/messages/usa/SPOOLER.RC" --smoke
```

The proof exercises the original row-to-queue mapping and original command
branches against scratch state. Native smoke displays the live original
resource UI and follows scratch queue changes. The original source, extracted
code and linked object/program remain in the private directory, not Git.
