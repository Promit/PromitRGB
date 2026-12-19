# PromitRGB file formats

PromitRGB keeps everything in JSON files. Three of them are meant to be shared or edited by hand; each has a JSON Schema in [`schemas/`](schemas/):

| File | What it is | Schema |
|---|---|---|
| Preset file (`*.promitrgb-preset.json`) | One preset, exported to share or keep | [`preset.schema.json`](schemas/preset.schema.json) |
| Profile file (`*.promitrgb-profile.json`) | A profile and its presets, exported to share or keep | [`profile-bundle.schema.json`](schemas/profile-bundle.schema.json) |
| Layout file (`<config>/layouts/*.json`) | A hand-made drawing of a device | [`layout.schema.json`](schemas/layout.schema.json) |
| Device file (`<config>/devices/*.json`) | PromitRGB's own record of one device | none: internal, may change |

`<config>` is `%APPDATA%\PromitRGB` on Windows, `~/Library/Application Support/PromitRGB` on macOS, and `$XDG_CONFIG_HOME/promitrgb` (usually `~/.config/promitrgb`) elsewhere. The `PROMITRGB_CONFIG_DIR` environment variable overrides it.

## Common rules

- **Encoding:** UTF-8 JSON. Field order doesn't matter.
- **Unknown fields are ignored** when reading, so a file written by a newer PromitRGB usually still loads in an older one, minus what the older one doesn't know about. Preset files carry a `version` for changes that can't work that way (see below).
- **Colours** are objects with `r`, `g` and `b`, each 0–255: `{ "r": 255, "g": 128, "b": 0 }`.
- **LED numbers** are the device's own LED indices as OpenRGB reports them, counting from 0. They are only meaningful for the same device model and OpenRGB driver; the same number can be a different key on another keyboard.
- **Device names** are exactly what OpenRGB reports, vendor and name separately (`"Logitech"`, `"Logitech G815 RGB Mechanical Gaming Keyboard"`).

### Using the schemas in an editor

Add a `$schema` field pointing at the schema to get checking and completion in editors that support JSON Schema (VS Code does without extensions). PromitRGB ignores it, like any unknown field. Until the schemas are published somewhere, point at a local copy, for example `"$schema": "file:///D:/Projects/PromitRGB/promitrgb/docs/schemas/layout.schema.json"`.

## Preset files

Written by **Export…** in the preset row; read by **Import…**. One preset per file. The suggested name is `<preset name>.promitrgb-preset.json`, but any name works.

```json
{
  "format": "promitrgb-preset",
  "version": 1,
  "device": {
    "vendor": "Logitech",
    "name": "Logitech G815 RGB Mechanical Gaming Keyboard",
    "led_count": 117
  },
  "preset": {
    "id": "08d9e296-bbbc-dcaa-0250-a77dd2e25adb",
    "name": "Night",
    "mode": {
      "name": "Direct",
      "speed": 0,
      "brightness": 0,
      "direction": "Left",
      "colors": []
    },
    "lighting": {
      "base": { "r": 20, "g": 20, "b": 60 },
      "groups": [
        {
          "id": 1,
          "name": "WASD",
          "leds": [27, 43, 44, 45],
          "color": { "r": 255, "g": 120, "b": 0 },
          "visible": true
        }
      ],
      "individual": {
        "0": { "r": 255, "g": 0, "b": 0 }
      }
    }
  }
}
```

| Field | Meaning |
|---|---|
| `format` | Always `"promitrgb-preset"`. Anything else is refused. |
| `version` | Format version, currently `1`. PromitRGB refuses a file with a higher version than it knows, and says so. |
| `device` | The device the preset was made on: `vendor`, `name`, `led_count`. Used to warn when importing onto a different device. |
| `preset.id` | The preset's id, which profiles use to find it. Importing always gives the copy a new one. |
| `preset.name` | The preset's name. |
| `preset.mode` | The mode, or `null` for "whatever per-key mode the device has". See [Modes](#modes). |
| `preset.lighting` | The colours, as a layer stack. See [Lighting](#lighting). |

### Lighting

Colours are worked out in three layers, later layers winning:

1. **`base`**: every LED nothing else sets.
2. **`groups`**, in order, lowest priority first: each visible group colours its `leds`. A group with `"visible": false` is kept but has no effect (`visible` defaults to `true`).
3. **`individual`**: per-LED colours, always on top. Keys are LED numbers written as strings (JSON object keys are always strings).

`id` is a group's identity within one device; it survives renaming and reordering. In an exported file it only needs to be unique within the file.

### Modes

`mode.name` is OpenRGB's name for the mode (`"Direct"`, `"Static"`, `"Breathing"`, …); modes are found by name, not position, because the order can differ between OpenRGB versions. If the device has no mode with that name, the preset's `lighting` is applied in the device's per-key mode instead.

`speed` and `brightness` are in the device's own units and are kept within its current range. `direction` is one of `Left`, `Right`, `Up`, `Down`, `Horizontal`, `Vertical` and is ignored by modes without one. `colors` holds a mode's own colours (Static's colour, Breathing's pair); it's empty for per-key modes like Direct, whose colours come from `lighting`.

### What happens on import

- **Name:** if the device already has a preset with that name, the import becomes `Name (2)`, `Name (3)`, ….
- **Groups:** a group with the **same name and the same LEDs** as one the device already has becomes that group, so its later edits are shared. Any other group is added to the device as a new group with a fresh `id`, renamed `Name (2)` if the name is taken. Groups are shared by all of a device's presets, so new groups appear (hidden) in its other presets too.
- **Fit:** a file that colours an LED number the device doesn't have is refused. A file from a different device that does fit is imported, with a warning that keys may not line up.
- PromitRGB switches to the imported preset; Ctrl+Z goes back.

### Version history

| Version | Change |
|---|---|
| 1 | First version. |

The version goes up only when an older PromitRGB would misread a newer file. Adding a field that older versions can safely ignore doesn't change it.

## Profile files

Written by **Export…** on a profile's page; read by **Import…** on the Profiles page. A profile on its own only names presets by id, which mean nothing anywhere else, so a profile is always exported with its presets. The suggested name is `<profile name>.promitrgb-profile.json`.

```json
{
  "format": "promitrgb-profile-bundle",
  "version": 1,
  "profile_id": "ac0356f1-bbea-579e-29bc-6c00ad6384cb",
  "name": "Evening",
  "entries": [
    {
      "device": {
        "vendor": "Logitech",
        "name": "Logitech G815 RGB Mechanical Gaming Keyboard",
        "led_count": 117
      },
      "device_id": "9d82d94459089eab",
      "preset": {
        "id": "f41a0745-acd8-f44a-601c-d748b5b59dbd",
        "name": "Night",
        "mode": null,
        "lighting": { "base": { "r": 20, "g": 0, "b": 60 } }
      }
    }
  ]
}
```

| Field | Meaning |
|---|---|
| `format` | Always `"promitrgb-profile-bundle"`. Anything else is refused. |
| `version` | `1`. Files with a higher version are refused. |
| `profile_id` | The profile's id, so importing the same profile again is recognised. |
| `name` | The profile's name. |
| `entries` | One per device: `device` and `preset` exactly as in a [preset file](#preset-files), and `device_id`, a hash that tells identical devices apart on the computer the file came from. No serial numbers are written. |

Only connected devices are exported; any the profile names that aren't connected (or whose preset no longer exists) are left out, and PromitRGB says which.

### What happens on import

- **Devices:** each entry goes to the device it was exported from, if that's connected; otherwise to the only connected device with the same vendor and name. Entries for devices that aren't connected, or where several identical ones are and none is the original, are skipped, as are presets that don't fit (see [preset import](#what-happens-on-import)), and PromitRGB says which.
- **Presets** keep their ids, so the profile finds them. Groups are joined as for a preset file; a name that's taken becomes `Name (2)`.
- **Already here:** if a device already has a preset with the same id, or the profile itself is already here, PromitRGB asks:
  - **Overwrite** replaces those presets, and the profile, with the file's.
  - **Keep existing** leaves them as they are. A preset that's the same as the file's is used as is; one that differs gets the file's version added as a copy, and the profile is added as a new one pointing at those copies (unless it ends up the same as the one here).

## Layout files

A layout file replaces the drawing PromitRGB generates for a device, for keyboards whose generated layout is wrong or to draw something that isn't a keyboard. Files live in `<config>/layouts/`; **Save as layout file** on the device page writes the generated layout there as a starting point, and **Reload layout files** picks up edits without restarting.

```json
{
  "device": {
    "vendor": "Logitech",
    "name": "Logitech G815 RGB Mechanical Gaming Keyboard",
    "led_count": 117
  },
  "physical": "ansi",
  "image": "g815.png",
  "key_opacity": 0.7,
  "width": 23.25,
  "height": 7.5,
  "keys": [
    { "led": "Key: Escape", "x": 1.25, "y": 1.25, "w": 1, "h": 1 },
    { "led": "Logo", "x": 0, "y": 0, "w": 1, "h": 1, "label": "G" }
  ]
}
```

| Field | Meaning |
|---|---|
| `device` | Which device the file is for. It's used only when `vendor`, `name` and `led_count` all match exactly. |
| `physical` | `"ansi"` or `"iso"`: use the file only for that keyboard shape. Leave it out for both. |
| `image` | Optional picture drawn behind the keys, stretched to `width` × `height`. A relative path is relative to the layout file. |
| `key_opacity` | 0–1, default 1. Below 1 the image shows through the keys. |
| `width`, `height` | The drawing's size, in key units. |
| `keys` | The LEDs to draw. |

**Key units:** 1 is the width of a standard key (about 19 mm), so a standard key is `"w": 1, "h": 1`, a Tab key is about 1.5 wide and an ISO Enter about 2 tall. `x` and `y` are the key's top-left corner from the drawing's top-left.

**Keys** are matched by `led`, the LED's name exactly as OpenRGB reports it (`"Key: Escape"`, `"Key: Number Pad 7"`, `"Logo"`). If a device has two LEDs with the same name, each use of the name takes the next one. `label` is what to print on the key; without it, PromitRGB shortens the LED name (`"Key: Escape"` → `Esc`). LEDs the file doesn't list are hidden, and the device page counts them.

If a file can't be read, the device page says which file and why, and the generated layout is used.

## Device files

`<config>/devices/<device>-<hash>.json` holds one device's saved and recent colours, its groups, its presets and its working state (the lighting as last left, so nothing is lost without saving a preset). They're written by PromitRGB as you work and aren't meant to be edited: the format may change between versions without notice. The file name comes from the device's vendor and name plus a hash of those and its serial (or its USB location when it has no serial); the file itself names the device by vendor, name and that hash, never the serial. Copying the file to another computer's `devices/` folder moves everything for that device. To share a single preset, use **Export…** instead.
