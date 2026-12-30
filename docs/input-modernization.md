# Native input improvements

The original window frame, icons, menus, typefaces and palette are retained.

- Program Manager: click selects; double-click or Enter launches the selected item. Arrow keys select spatial neighbours, Tab/Shift+Tab change selection, and Escape closes an open menu without quitting a group. File > Open launches the selected item. A menu follows the pointer only while it is open; hovering never launches an item. Commands without a native implementation appear disabled instead of silently doing nothing.
- Notepad: click moves the caret; drag selects text; Shift-click extends selection. Scroll the document with the mouse wheel. Home/End, arrows, Page Up/Down, Ctrl+A, Ctrl+F and Ctrl+S work with the native editor. Ctrl+S writes a new file at an explicitly configured output path (the old original-backed editor does not yet offer a general file picker or overwrite workflow). It does not overwrite an existing file.
- Both applications have real X11 input regression tests under Xvfb; the tests use isolated temporary files.

Program Manager automatically reflows generated group icons across wider or narrower windows. The selected icon remains selected; the wheel or classic scrollbar exposes icons below a small viewport. Resource chooser dialogs advertise fixed-size hints to the window manager. The resize regression checks launches after both a wider layout and a small scrolled layout.
