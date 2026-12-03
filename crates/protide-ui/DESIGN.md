# Protide Design Language

> Single source of truth for colors, spacing, sizing, and interaction patterns.
> When building UI, match what's here - don't invent new values.

---

## Principles

1. **IDE-density first.** Every pixel earns its place. Use compact rows (32px), not
   generous padding. Copy Zed, not a consumer app.
2. **Dark-native.** The dark palette is the canonical reference. Light is derived.
3. **Semantic tokens, never raw hex.** Always reference `theme.colors.*`, never
   hard-code a color value in component code.
4. **Accent = green (dark) / blue (light).** Accent marks the single active/selected
   state. Don't use accent for decoration.
5. **One elevated surface per stack.** `bg_elevated` is for selected rows and
   floating elements only - don't nest elevated surfaces.
6. **Square corners.** No rounded corners anywhere, ever.

---

## Color Tokens

### Backgrounds (dark → light)

| Token | Dark | Light | Use |
|---|---|---|---|
| `bg_primary` | `#0d0d0f` | `#ffffff` | App chrome, main canvas |
| `bg_secondary` | `#0f0f12` | `#f3f3f3` | Aside, side columns |
| `bg_tertiary` | `#131316` | `#e8e8e8` | Inputs, selects, table heads |
| `bg_elevated` | `#18181d` | `#ffffff` | Selected rows, dialogs, menus, secondary buttons |
| `bg_chip` | `#1c1c21` | `#e8e8e8` | Count chips, kbd keys, tooltips |
| `bg_dock` | `#0b0b0d` | `#ffffff` | Bottom dock |

Hover and selection:

| Token | Dark | Light | Use |
|---|---|---|---|
| `hover` | `#1a1a1f` | black 4% | Icon and menu buttons |
| `row_hover` | `#151519` | black 4% | Tree and list rows |
| `menu_hover` | `#222228` | `#ebebeb` | Menu items |
| `selected_bg` | `#18181d` | accent 15% | Selected row, plus `left_bar(accent)` |
| `hover_overlay` / `active_overlay` | white 3.5% / 5.5% | black 4% / 8% | Additive overlays |

### Text

| Token | Dark | Light | Use |
|---|---|---|---|
| `text_primary` | `#e4e4ed` | `#1e1e1e` | Body text, labels |
| `text_soft` | `#a8a8b8` | `#3a3a3a` | Button labels, dialog descriptions, kbd keys |
| `text_secondary` | `#9898a7` | `#4a4a4a` | Captions, subtitles, table headers |
| `text_muted` | `#818195` | `#686868` | Placeholder, disabled, dividers |
| `text_on_accent` | `#0a0a0c` | `#ffffff` | Text on accent and error fills |

Every text colour reaches 4.5:1 (WCAG AA) on every background of its theme, pinned by
the contrast tests in `theme/colors.rs`.

### Borders

| Token | Use |
|---|---|
| `border` | Default divider between surfaces (`#222227` dark) |
| `border_control` | Inputs, buttons, menus, dialogs (`#2c2c33` dark) |
| `border_strong` | Empty checkbox (`#3a3a44` dark) |
| `border_focused` | Input focus border (= `accent`), plus the 3px `focus_ring` |

### Accent

| Token | Dark | Light |
|---|---|---|
| `accent` | `#4ade80` (green) | `#006bb2` (blue) |
| `accent_hover` | `#6ee7a0` | `#005a96` |

Accent tints (use these for backgrounds, not the raw accent):

| Purpose | Expression |
|---|---|
| Badge / pill background | `accent.opacity(0.12)` |
| Active tab background | `accent.opacity(0.15)` |
| Active tab border | `accent` (full opacity) |
| Hover on accent-tinted element | `accent.opacity(0.25)` |
| Inactive badge border | `accent.opacity(0.35)` |

### HTTP Methods

| Method | Color |
|---|---|
| GET | `method_get` - green `#6fd897` |
| POST | `method_post` - blue `#7cb4fb` |
| PUT | `method_put` - yellow `#f5c55a` |
| PATCH | `method_patch` - orange `#f9a86a` |
| DELETE | `method_delete` - red `#f58b8b` |
| HEAD | `method_head` - purple `#c9a5f8` |
| OPTIONS | `method_options` - slate `#a8a8b8` |

Nothing but the accent is `#4ade80` green, so GET and success are desaturated.
Use `theme.method_color(method_str)` - never match manually.
Method labels are plain mono 11/600 text in the method colour.

### Protocols

| Protocol | Color |
|---|---|
| WebSocket | `protocol_ws` - `#5fd3b0` |
| gRPC | `protocol_grpc` - `#9ba3fa` |
| GraphQL | `protocol_graphql` - `#f58fc4` |

`variable` (`#c9a5f8`) colours `{{var}}` references.

### Status Codes

| Range | Token |
|---|---|
| 2xx | `status_success` (green) |
| 3xx | `status_redirect` (yellow) |
| 4xx | `status_client_error` (red) |
| 5xx | `status_server_error` (red) |

Use `theme.status_color(status_code)` - never match manually.

### Semantic Alerts

| Token | Color |
|---|---|
| `success` | green |
| `warning` | yellow |
| `error` | red |
| `info` | blue |

---

## Typography

All sizes are in pixels. Use `text_size(px(theme::text::X))`.

| Constant | px | Use |
|---|---|---|
| `BADGE` | 9 | History method badge, collaboration flyout and mock field labels only |
| `HINT` | 10 | Dialog kbd keys, the "Cmd+F to search" hint, response table heads |
| `META` | 11 | Counts, chips, column labels, status bar |
| `BODY` | 12 | Body text, rows, tabs, menus, buttons |
| `EMPHASIS` | 13 | URL, Send, empty state titles, alert descriptions |
| `DIALOG_TITLE` | 14 | Dialog titles |
| `ALERT_TITLE` | 15 | Alert titles |
| `ABOUT_TITLE` | 20 | About title |

Code views use `CODE_FONT_SIZE` (12.5).

**Weights:**

| Weight | Use |
|---|---|
| `FontWeight::MEDIUM` | Standard labels, nav items |
| `FontWeight::SEMIBOLD` | Section titles, tab active state, input labels |
| `FontWeight::BOLD` | Method labels in chips |

Font family: the system UI font for chrome, JetBrains Mono (`MONO_FONT`) for code,
URLs, methods and other machine text.

---

## Spacing

Steps in `theme::space`: `XS` 4, `SM` 6, `MD` 8, `LG` 12, `XL` 16, `XXL` 20.

Common padding patterns:
- Row and menu item horizontal padding: 12
- Tab horizontal padding: 12
- Dialog padding: 20
- Inline icon to text gap: 6 or 8

---

## Component Heights

All interactive components of the same tier share a height. **Never** mix tiers
within the same row.

| Constant | px | Use |
|---|---|---|
| `INPUT_XS` | 24 | Inline / micro inputs |
| `INPUT_SM` | 28 | Text fields, selects, buttons, icon buttons |
| `DIALOG_BUTTON` | 30 | Dialog footer buttons |
| `INPUT_MD` | 32 | URL row controls, listbox options |
| `PANEL_HEADER` | 32 | Sub bars, sub strips, response status row |
| `TAB_STRIP` | 36 | Every tab strip |
| `TOOLBAR` | 40 | Column headers (code generation, API Explorer) |
| `TITLE_BAR` | 44 | Title bar |
| `URL_BAR` | 56 | URL row |
| `STATUS_BAR` | 26 | Status bar |
| `RAIL` / `RAIL_BUTTON` | 48 / 36 | Left rail |
| `TREE_ROW` / `MENU_ROW` / `KV_ROW` | 28 / 28 / 36 | Rows |

Aside widths (`ASIDE*`) and dock heights (`DOCK*`) live there too, and
`SidebarView::width` / `DockTab::height` pick them per view.
Use `theme.sizes.*` (Pixels) or `theme::sizes::*` (f32) in code.

### Drag Handles

Use `ui_kit::resize_handle`: 4px (`RESIZE_HANDLE`), `cursor_row_resize` /
`cursor_col_resize`, transparent until hovered or dragged, then `accent.opacity(0.6)`.

---

## Corners

Square everywhere, dots and avatars included. gpui-component's `radius` and
`radius_lg` are 0, set in `theme::install`. Never call `rounded*`.

---

## Icons

Source: Lucide (ISC), from `gpui-component-assets` plus the extra SVGs in
`crates/protide/assets/icons` served by `ProtideAssets`. Use `icon(PATH, SIZE, COLOR)`.

| Constant | px | Use |
|---|---|---|
| `ICON_SM` | 12 | Chevrons, checks |
| `ICON_MD` | 14 | Row, menu and button icons |
| `ICON_LG` | 16 | Icon buttons |
| `ICON_XL` | 18 | Rail buttons, empty state tiles |

Icon color rules:
- Default state: `text_secondary`
- Hover: `text_primary`
- Active / selected: `accent`
- Destructive: `error`

---

## Interaction States

- Hover: `hover` on buttons, `row_hover` on rows, `menu_hover` on menu items.
- Selected row: `selected_bg` plus `ui_kit::left_bar(accent)`.
- Active tab: `text_primary` plus `ui_kit::bottom_bar(accent)` (`tab_item` does it).
- Focus: `border_focused` border plus `ui_kit::focus_ring(accent)` (`ui_kit::field` does it).
- Disabled: `.opacity(theme::DISABLED_OPACITY)` on the whole element, no click handler.

---

## Components

Build every control from the UI kit (`components/ui_kit/`, re-exported as
`protide_ui::ui_kit`): buttons, checkbox, fields, selects, menus, listboxes,
dialog shells, KV and data table pieces, kbd chips, count chips, status dots,
tab strips, empty states, tooltips. Its module doc lists each piece and when
to use it. Never copy a piece's styling into a screen.

### Content Toolbar (sub-tab action bars)

Rows that sit above content (e.g. the response body row with format badge and Copy
button). Height is implicit - whatever the tallest child needs. Always push action
buttons to the **right** using a `flex_1` spacer, **not** `justify_between`.

```rust
div()
    .w_full().flex().items_center().relative()
    // Left: info content (badges, counts, labels)
    .child(div().flex().items_center().gap(px(8.0))
        .child(badge)
        .child(caption_text)
    )
    // Right: action button - absolute right_0, not flex-based
    .child(
        div()
            .absolute().right_0()
            .flex().items_center()
            .bg(bg_primary)   // cover left content if row is narrow
            .child(copy_button)
    )
```

**Never use `justify_between` or `flex_1` spacer** for this - flex child widths
do not resolve reliably inside `overflow_scroll` regions in GPUI. Absolute
positioning is the only guaranteed approach.

---

## Layout

### Main Window

```
┌──────────────┬─────────────────────────────┬───────────────┐
│              │  Tab bar (40px)             │               │
│  Explorer    │  URL bar (64px)             │  Response /   │
│  sidebar     │  Tab content (flex_1)       │  Codegen      │
│  (250px def) ├─────────────────────────────│  panel        │
│              │  Response panel             │  (400px def)  │
│              │  (320px default height)     │               │
└──────────────┴─────────────────────────────┴───────────────┘
Status bar (24px)
```

All split positions persist to `~/.config/protide/prefs.json`.

### Explorer Sidebar (left)

```
Header (40px) - workspace name + new-request button
─────────────────────────────────────────────────
Collections (collections_h, default 220px, resizable)
drag handle (4px)
History (flex_1, scrollable)
drag handle (4px, visible when env editor open)
Environment (auto / env_h when editor open)
```

### Request Scripts Tab

```
Pre-request header (36px, collapsible)
  Pre-request editor (script_pre_h, default 160px, resizable)
  drag handle (4px)
Post-response header (36px, collapsible)
  Post-response editor (script_post_h, default 160px, resizable)
  drag handle (4px)
Tests header (36px, collapsible)
  Tests editor (flex_1)
```

### Persistence Keys (`prefs.json`)

| Key | Default | What |
|---|---|---|
| `main.sidebar_width` | 250 | Explorer panel width |
| `main.request_height` | 320 | Request/response split |
| `main.mock_server_width` | 320 | Mock server panel width |
| `main.codegen_panel_width` | 400 | Code generation panel width |
| `explorer.collections_h` | 220 | Collections section height |
| `explorer.env_h` | 200 | Env editor height |
| `request.script_pre_h` | 160 | Pre-request editor height |
| `request.script_post_h` | 160 | Post-response editor height |

---

## Do / Don't

| Do | Don't |
|---|---|
| `theme.colors.accent` | Hard-code `rgb(0x4ade80)` |
| `theme.method_color("GET")` | Match on method string yourself |
| `theme.status_color(200)` | Match on status range yourself |
| Use `sizes::PANEL_HEADER` (32px) for section headers | Use arbitrary heights like `h(px(30.0))` |
| Use `ICON_SM/MD/LG` constants | Use arbitrary icon sizes like `size(px(12.0))` |
| `accent.opacity(0.12)` for badge bg | Full accent background on badges |
| `text_muted` for placeholder text | `text_secondary` or lower |
| `border_1()` + `border_color(border)` for default input border | Custom border widths |
| `absolute().right_0()` to right-align toolbar actions | `justify_between` or `flex_1` spacer (unreliable inside overflow_scroll) |
