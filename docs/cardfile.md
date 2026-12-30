# Cardfile native component

Cardfile now uses a bounded independent Rust data model for native sorted record storage, index lookup, cyclic body search, selection, addition, deletion and editing. Original menu and dialog resources are retained for display. The historical feature name remains for compatibility.

~~~sh
cargo build --locked --release --no-default-features --features original-cardfile --bin accessory-cardfile
~~~

Run the native binary:

~~~sh
accessory-cardfile --proof
accessory-cardfile local-original/apps/cardfile/messages/usa/CARDFILE.RC local-original/apps/cardfile/CARDFILE.H
~~~

The RC's actual MTINDEX menu is read at runtime, as are dialog captions from
the sibling CARDFILE.DLG. The Card View and List View are native X11 host
drawings. Rust methods implement sorted insertion/deletion, case-insensitive prefix lookup and forward/reverse cyclic text search across cards. The supported host comparison primitives implement
single-byte ANSI text with ASCII case folding; locale-specific DBCS/collation
is not yet available.

Use Card/Add (F7), Edit/Index (F6) to rename, Card/Delete with confirmation,
Card/Duplicate, Search/Go To (F4), Search/Find and Find Next (F3, Shift+F3
for reverse). Card text is editable; arrow buttons and PageUp/PageDown
move between cards. The selected search match is highlighted.

To read an existing text-only MGC/RRG Cardfile file read-only, supply
--open /path/to/input.crd. To authorize creating a new MGC CRD output through
File/Save or Save As, specify --save-new /path/to/new.crd. Existing paths are
never overwritten. The native reader validates the original 52-byte header
table, offsets, string terminators, text lengths and nonoverlapping payloads.
It rejects embedded graphics/OLE records, not discarding them. The writer
creates new text-only MGC files with 16-bit little-endian count/length fields,
valid header/data offsets and empty-picture markers. The reader and writer are Rust, with no legacy linking. Text data is currently
limited to the single-byte Latin-1 host encoding and 450 bytes per card.

Proof checks sorted addition and deletion, repeat/cyclic text search both ways,
case-insensitive index lookup and text-only CRD round-trip/rejection of
invalid offsets. The Xvfb smoke opens an actual X11 window with original menu
and dialog resources. Synthetic test cards stay outside the Git repository.

Current limitations: no full Win16 edit control semantics, no embedded
pictures/OLE or DBCS, no dialling, printing, clipboard or full original
dialog procedures; native text-only card management and searching are real.

Resizing reflows body text and changes the visible list row count; list hit targets, card stack, navigation and modal inputs use current client dimensions. ICCCM minimum is 340×230. The current editor scrolls its visible body lines to keep the caret line visible.
