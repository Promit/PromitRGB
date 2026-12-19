"""Writes zone-shapes.controllers.json: made-up devices covering the zone shapes the real
fixtures don't (G815: one matrix; iCUE LINK hub: ringed matrices; ASRock board: linear
and resizable; EVGA card: single lights), and a keyboard with a separate underglow.

    python fixtures/make_zone_shapes.py

The devices are invented ("PromitRGB Test ..."), so nothing here describes real hardware.
"""

import json
from pathlib import Path

NO_LED = 0xFFFFFFFF


def mode(name, flags, color_mode, speed=None):
    m = {
        "name": name,
        "flags": flags,
        "speed_min": 0,
        "speed_max": 0,
        "brightness_min": 0,
        "brightness_max": 0,
        "colors_min": 0,
        "colors_max": 0,
        "speed": 0,
        "brightness": 0,
        "direction": "Left",
        "color_mode": color_mode,
        "colors": [],
    }
    if speed:
        m.update(speed_min=speed[0], speed_max=speed[1], speed=speed[2])
    return m


MODES = [
    mode("Direct", "HAS_PER_LED_COLOR", "PerLed"),
    mode("Static", "HAS_PER_LED_COLOR", "PerLed"),
    mode("Rainbow", "HAS_SPEED", "None", (100, 0, 50)),
    mode("Off", "", "None"),
]


def zone(name, kind, count, lo=None, hi=None, flags="", segments=(), matrix=None):
    return {
        "name": name,
        "kind": kind,
        "leds_min": count if lo is None else lo,
        "leds_max": count if hi is None else hi,
        "leds_count": count,
        "matrix_map": matrix,
        "segments": [
            {
                "name": n,
                "kind": "Linear",
                "start_idx": start,
                "leds_count": n_leds,
                "matrix_map": None,
                "flags": "",
            }
            for n, start, n_leds in segments
        ],
        "flags": flags,
        "active_mode": -1,
        "modes": [],
        "display_name": "",
    }


def controller(name, device_type, zones):
    leds = [
        {"name": f"{z['name']}, LED {i + 1}"}
        for z in zones
        for i in range(z["leds_count"])
    ]
    return {
        "device_type": device_type,
        "name": name,
        "vendor": "PromitRGB test",
        "description": "Made-up device for trying zone shapes",
        "version": "1",
        "serial": "",
        "location": f"TEST: {name}",
        "active_mode": 0,
        "modes": MODES,
        "zones": zones,
        "leds": leds,
        "colors": [{"r": 0, "g": 0, "b": 0} for _ in leds],
        "led_display_names": [],
        "flags": "LOCAL",
        "display_name": "",
        "configuration": "",
    }


RESIZABLE = "MANUALLY_CONFIGURABLE_SIZE"


def panel_matrix(width, height, holes):
    """Row-major cells numbering the LEDs left to right, top to bottom, skipping holes."""
    cells, n = [], 0
    for y in range(height):
        for x in range(width):
            if (x, y) in holes:
                cells.append(NO_LED)
            else:
                cells.append(n)
                n += 1
    return {"height": height, "width": width, "cells": cells}, n


strip_controller = controller(
    "PromitRGB Test Strip Controller",
    "LedStrip",
    [
        zone("Status light", "Single", 1),
        zone("Short strip", "Linear", 8),
        zone("Long strip", "Linear", 45),
        zone("Fan ring", "LinearLoop", 16, segments=[("Top half", 0, 8), ("Bottom half", 8, 8)]),
        zone(
            "Segmented bar",
            "Segmented",
            12,
            segments=[("Left", 0, 4), ("Middle", 4, 4), ("Right", 8, 4)],
        ),
        zone("Channel 1", "Linear", 24, lo=0, hi=60, flags=RESIZABLE),
        zone("Channel 2", "Linear", 0, lo=0, hi=60, flags=RESIZABLE),
        # Not resizable and empty: nothing to show, so no tab.
        zone("Unused port", "Linear", 0),
    ],
)

matrix, panel_leds = panel_matrix(6, 4, {(0, 0), (5, 3)})
panel = controller(
    "PromitRGB Test Panel",
    "Light",
    [
        zone("Panel", "Matrix", panel_leds, matrix=matrix),
        # A long strip on a device that also has a matrix.
        zone("Edge strip", "Linear", 30),
    ],
)

# A full-size keyboard with an underglow, reported the way our OpenRGB fork reports
# keyboards like that: a 6 x 22 key grid whose empty spots are LEDs named "", then a
# 3 x 22 underglow grid whose LED names repeat on every row.
K = "Key: "
KEY_ROWS = [
    ["", "Escape", "", "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11",
     "F12", "Print Screen", "Scroll Lock", "Pause/Break", "Media Previous",
     "Media Play/Pause", "Media Next", "Media Mute"],
    ["", "`", "1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "-", "=", "Backspace",
     "Insert", "Home", "Page Up", "Num Lock", "Number Pad /", "Number Pad *",
     "Number Pad -"],
    ["", "Tab", "Q", "W", "E", "R", "T", "Y", "U", "I", "O", "P", "[", "]", "\\ (ANSI)",
     "Delete", "End", "Page Down", "Number Pad 7", "Number Pad 8", "Number Pad 9",
     "Number Pad +"],
    ["", "Caps Lock", "A", "S", "D", "F", "G", "H", "J", "K", "L", ";", "'", "#", "Enter",
     "", "", "", "Number Pad 4", "Number Pad 5", "Number Pad 6", ""],
    ["", "Left Shift", "\\ (ISO)", "Z", "X", "C", "V", "B", "N", "M", ",", ".", "/", "",
     "Right Shift", "", "Up Arrow", "", "Number Pad 1", "Number Pad 2", "Number Pad 3",
     "Number Pad Enter"],
    ["", "Left Control", "Left Windows", "Left Alt", "", "", "", "Space", "", "", "",
     "Right Alt", "Right Fn", "Menu", "Right Control", "Left Arrow", "Down Arrow",
     "Right Arrow", "", "Number Pad 0", "Number Pad .", ""],
]
assert all(len(r) == 22 for r in KEY_ROWS)
key_cells = [i if n else NO_LED for i, n in enumerate(sum(KEY_ROWS, []))]
key_zone = zone("Keyboard", "Matrix", 132, matrix={"height": 6, "width": 22, "cells": key_cells})
glow_zone = zone(
    "Underglow", "Matrix", 66, matrix={"height": 3, "width": 22, "cells": list(range(66))}
)
underglow_keyboard = controller("PromitRGB Test Keyboard with Underglow", "Keyboard", [key_zone, glow_zone])
underglow_keyboard["leds"] = [{"name": K + n if n else ""} for n in sum(KEY_ROWS, [])] + [
    {"name": f"Underglow LED {x + 1}"} for _ in range(3) for x in range(22)
]

out = Path(__file__).with_name("zone-shapes.controllers.json")
out.write_text(
    json.dumps([[0, strip_controller], [1, panel], [2, underglow_keyboard]], indent=2) + "\n", encoding="utf-8", newline="\n"
)
print(f"wrote {out}")
