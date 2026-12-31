# Slint for the modeling canvas

- Status: accepted
- Date: 2026-12-31

## Context and Problem Statement

PLAN.md chose Slint and asked for a throwaway spike to check that it can carry
the modeling canvas before investing in the GUI.

## Considered Options

- Keep Slint
- Choose another GUI toolkit

## Decision Outcome

Chosen option: keep Slint. The spike (branch `37-slint-spike`, Slint 1.19.1,
not merged) was tried on macOS with a trackpad: dragging linked cards is fluid,
and pinch zoom works well.

### Lessons

- `Flickable` competes with card dragging for mouse drags. Set
  `mouse-drag-pan-enabled: false` and pan with the wheel or the trackpad.
- Cmd + scroll is awkward on a trackpad. `ScaleRotateGestureHandler` gives
  pinch zoom, and has to wrap the cards so that the gesture works over them.
  Keep Cmd/Ctrl + scroll for mice.
- Zoom is not free: every position, size and font size is multiplied by the
  factor.
- Text is unreadable when zoomed far out. Entities will need less detail below
  a threshold.
- Trackpad panning is usable and could be refined.

### Not covered

- Linux and Windows.
- Performance with many entities and on low-end machines, which PLAN.md
  targets. The spike had three rectangles.
