# Changelog

## Unreleased

- `.xlsm` workbooks open read-only until their macros are written back with them.
- Live co-editing: a lease refused because the other editors cannot be reached, or whose scope
  cannot be computed, refuses the edit and tells the person; a cell edit's or a drag's lease is
  reconfirmed before it commits; new drawing objects take no lease; whole-sheet leases on
  different sheets no longer collide.

## 0.1.0

First public version.
