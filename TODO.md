########################
# INFO IMPORTANT

use TODO.md to know what to do, delete and insert in this file what is done and what you think the next step for features is, I will personally review them here.

########################
# features / changes


# next steps I suggest
-elements panel: highlight the element under the cursor and jump to it in the editor
-file menu: open a file without a project
-palette: show recently opened files first
-settings: remember the selected settings page between runs
-settings: add a "reset to defaults" button
-editor: remember the open tabs between runs
-terminal: keep the scrollback when switching project (the shell restarts in the new folder today)

# bugs


## growing the terminal panel loses the output above
what happens: with a lot of output in a small panel, enlarging the panel loses the top of the scrollback.
why: the terminal is alacritty-based, and alacritty drops scrollback lines when the screen grows;
then ConPTY repaints the shell top-aligned in the new pty size, covering the lines that were pulled in.
status: investigated and measured (history went from N lines to 0 on growth). A reliable fix needs
changes inside alacritty/ConPTY; a possible design fix is a terminal that keeps its logical height
fixed and paints only the bottom part of the grid. Workaround for now: keep the panel at a size you
like, or pipe long output (`dir | more`).
  |
  |- alternative?: https://github.com/quinntyx/egui-terminal
