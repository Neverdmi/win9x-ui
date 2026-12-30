# Calendar native component

Calendar now implements Gregorian date arithmetic, bounded month navigation, note storage, markers, month layout and pointer selection in independent Rust. The original localized menu and label resources still supply the appearance. The historical feature name remains for command compatibility; no original C object is needed.

~~~sh
cargo build --locked --release --no-default-features --features original-calendar --bin accessory-calendar
~~~

Run the compiled binary:

~~~sh
accessory-calendar --proof
accessory-calendar local-original/apps/calendar/messages/usa/CALENDAR.RC local-original/apps/calendar/CAL.H
~~~

Use --date YYYY-MM-DD for an initial date and --smoke for a bounded X11 test.
Original title and weekday/month string resources and menus are read from the
external RC file at runtime. Today's default is the host UTC date.

Rust routines calculate the full 1980â€“2099 date range, leap days,
weekdays, visible month grid and individual day rectangles. Sticky day
navigation across different month lengths, next/previous boundaries, click
mapping, jump/date selection, date-key lookup and marking/unmarking
use the Rust data model. Double-click enters an editable per-date
note view. The month view also has an editable note field. F8/F9 switch modes,
F6 toggles a box mark, arrows change selection, Previous/Next navigate, and
the corresponding resource menu actions are enabled. The X11 display and notes
storage are new Rust components; painting is not the original USER/GDI engine.

Proof exhaustively round-trips every day number in the supported range, checks
leap/sticky behavior, today and mark flags, month boundaries and native hit
testing. The X11 smoke opens a real window and traverses the day-mode path.

Full legacy .CAL data import/export, appointments, alarm execution, controls,
printing, scrolling of reduced-sized month views and all original dialogs
remain unimplemented. Current notes and markers live in memory only.

The month grid, day-cell hit rectangles and note pane are recomputed on X11 resize, while title/navigation and note text remain readable at fixed font sizes. The day-note view wraps at current width. ICCCM minimum is 416×300.
