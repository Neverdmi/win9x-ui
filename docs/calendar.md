# Calendar native component

The optional original-calendar feature links 21 original Calendar routines
extracted unchanged from an external authorized local source tree. The build
tool prints the exact hashes and stores the original function source/object
outside Git. The new Rust host uses native X11 and in-memory date descriptors.
No proprietary assets or C code are included.

On x86-64 Linux, install Python, GCC and Rust, then build:

~~~sh
python3 tools/prepare-calendar.py /path/to/authorized/apps/calendar /path/to/private-calendar
CARGO_TARGET_DIR=/path/to/private-calendar/target RUSTFLAGS="-C link-arg=/path/to/private-calendar/calendar-local.o" cargo build --locked --release --features original-calendar --bin accessory-calendar
~~~

Run the compiled binary:

~~~sh
accessory-calendar --proof
accessory-calendar /path/to/authorized/apps/calendar/messages/usa/CALENDAR.RC /path/to/authorized/apps/calendar/CAL.H
~~~

Use --date YYYY-MM-DD for an initial date and --smoke for a bounded X11 test.
Original title and weekday/month string resources and menus are read from the
external RC file at runtime. Today's default is the host UTC date.

Original native routines calculate the full 1980–2099 date range, leap days,
weekdays, visible month grid and individual day rectangles. Sticky day
navigation across different month lengths, next/previous boundaries, click
mapping, jump/date selection, binary date-descriptor lookup and marking/unmarking
execute original C control flow. Double-click triggers the original mouse
handler's DayMode request, which the Rust host displays as an editable per-date
note view. The month view also has an editable note field. F8/F9 switch modes,
F6 toggles a box mark, arrows change selection, Previous/Next navigate, and
the corresponding resource menu actions are enabled. The X11 display and notes
storage are new Rust components; painting is not the original USER/GDI engine.

Proof exhaustively round-trips every day number in the supported range, checks
leap/sticky behavior, today and mark flags, month boundaries and original hit
testing. The X11 smoke opens a real window; the separate physical XTest probe
selected a date, double-clicked into day mode and marked the selected day via
the original C method.

Full legacy .CAL data import/export, appointments, alarm execution, controls,
printing, scrolling of reduced-sized month views and all original dialogs
remain unimplemented. Current notes and markers live in memory only.
