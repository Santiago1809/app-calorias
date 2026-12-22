---
name: sôma
description: A personal calorie tracker that logs meals from a photo and presents the day as a running-balance statement.
colors:
  ground: "#0D0D0D"
  surface: "#1A1A1A"
  seam: "#2E2E2E"
  orange: "#FF5C00"
  text: "#FFFFFF"
  text-2: "#D4D4D4"
  text-3: "#A3A3A3"
  placeholder: "#8A8A8A"
  orange-ink: "#0D0D0D"
  focus: "#FF8A47"
  danger: "#FF6B5E"
typography:
  balance:
    fontFamily: "Syne, sans-serif"
    fontSize: "68px"
    fontWeight: 700
    lineHeight: 0.95
    letterSpacing: "-0.04em"
  detail-figure:
    fontFamily: "Syne, sans-serif"
    fontSize: "48px"
    fontWeight: 800
    lineHeight: 1
    letterSpacing: "-0.03em"
  title:
    fontFamily: "Syne, sans-serif"
    fontSize: "22px"
    fontWeight: 700
    lineHeight: 1.15
  body:
    fontFamily: "DM Sans, sans-serif"
    fontSize: "15px"
    fontWeight: 400
    lineHeight: 1.4
    fontFeature: "tabular-nums"
  label:
    fontFamily: "DM Sans, sans-serif"
    fontSize: "13px"
    fontWeight: 500
    lineHeight: 1.4
  column-head:
    fontFamily: "DM Sans, sans-serif"
    fontSize: "11px"
    fontWeight: 500
    lineHeight: 1.4
    letterSpacing: "0.06em"
rounded:
  sm: "10px"
  md: "14px"
spacing:
  s1: "4px"
  s2: "8px"
  s3: "12px"
  s4: "16px"
  s5: "20px"
  s6: "28px"
  s7: "40px"
  pad: "20px"
  tap: "48px"
  dock: "92px"
components:
  button-primary:
    backgroundColor: "{colors.orange}"
    textColor: "{colors.orange-ink}"
    rounded: "{rounded.md}"
    height: "56px"
    padding: "0 20px"
  button-primary-pressed:
    backgroundColor: "#E65300"
    textColor: "{colors.orange-ink}"
  button-primary-disabled:
    backgroundColor: "#3A2A20"
    textColor: "#8A7A70"
  button-secondary:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.text}"
    rounded: "{rounded.md}"
    height: "56px"
  button-danger:
    backgroundColor: "transparent"
    textColor: "{colors.danger}"
    rounded: "{rounded.md}"
    height: "56px"
  icon-button:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.text}"
    rounded: "{rounded.sm}"
    size: "48px"
  grams-input:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.text}"
    rounded: "{rounded.sm}"
    height: "48px"
    padding: "0 12px"
  text-input:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.text}"
    rounded: "{rounded.sm}"
    height: "52px"
    padding: "0 16px"
  notice:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.text}"
    rounded: "{rounded.md}"
    padding: "16px"
---

# Design System: sôma

## Overview

**Creative North Star: "The Daily Statement"**

sôma is a personal calorie tracker used at the table, one-handed, right before eating. Its Today screen is a bank statement for the day's calories: the daily goal is the opening balance, every logged meal is a debit line with its photo, timestamp, foods, amount spent and the balance that remained after it, and the screen always leads with what is left to spend today. After a photo is analyzed, the review screen previews the debit before it posts; saving appends the new line to the end of the statement with a brief orange wash and lowers the balance. The category's progress ring and breakfast/lunch/dinner cards are refused on purpose.

The world is near-black ground with dark surface panels joined by one-pixel seams, no shadows on panels, and typography that behaves like a printed statement: Syne carries the balance and screen titles at display scale, DM Sans with tabular figures carries every line item and label. Orange is scarce and meaningful; it marks the capture action, money spent (debits and consumed totals), and a correction that has not been saved yet. Everything else stays neutral so the next action and the number that matters are unmistakable in low light.

The product is one person's private tool: Spanish copy, no accounts, no gamification, no alerts or badges, and a single primary action docked at the bottom of every screen.

**Key Characteristics:**
- Running-balance statement layout, not a dashboard of rings or meal cards.
- Near-black ground (#0D0D0D) and surface panels (#1A1A1A) divided by 1px seams (#2E2E2E), never shadows.
- Orange (#FF5C00) restricted to capture, debit totals, and unsaved corrections.
- Syne display numerals at statement scale; DM Sans tabular figures for all supporting data.
- Fixed bottom dock with a 56px primary action; 48px minimum touch targets.

## Colors

A restrained dark palette: near-black neutrals, white text, and one signal orange that always means the same three things.

### Primary
- **Signal Orange** (#FF5C00): the capture action (`Tomar foto`), debit amounts and totals (`−455`, `Resta`, consumed-of-goal figure, meal-detail figure), and the grams field plus kcal value of an item changed but not yet saved. Text placed on orange uses **Orange Ink** (#0D0D0D), which holds the same 6.28:1 contrast as orange on ground.

### Neutral
- **Ground** (#0D0D0D): app background, screen ground, dock fade destination, text on orange.
- **Surface** (#1A1A1A): panels, notice cards, summary card, inputs, icon buttons, thumbnails, toast.
- **Seam** (#2E2E2E): 1px borders and dividers between panels and ledger rows.
- **Text** (#FFFFFF): headings, balance, primary values, active labels.
- **Text 2** (#D4D4D4): secondary copy, notice body, notice icons (stroke), `of` line, amounts-after.
- **Text 3** (#A3A3A3): labels, timestamps, units, hints, column heads, muted glyphs.
- **Placeholder** (#8A8A8A): input placeholder text, 5.04:1 on ground.

### Functional
- **Focus** (#FF8A47): 2px focus-visible outline and input focus border.
- **Danger** (#FF6B5E): destructive action text and invalid-field border/help only, never a fill.

### Named Rules
**The Three Jobs Rule.** Orange marks only capture, debit totals, and unsaved corrections. Error and notice icons, warnings, and decorative accents stay neutral (`--text-2` / `--text-3`); if an element is none of the three jobs, it is not orange.

**The Seam Rule.** Structure is drawn with 1px `#2E2E2E` lines and tonal steps between ground and surface, never with shadows, glows, or gradients on panels. The dock's fade to ground is the only gradient in the interface.

**The Contrast Floor Rule.** Supporting text never goes below `#A3A3A3` on ground or surface (7.7:1 and 6.9:1); orange text sits only on ground, surface, the 14% orange wash (4.74:1), or with ink on orange.

## Typography

**Display / Body / Label Fonts:** Syne (self-hosted variable, 400–800) for balance figures, the brand, detail figures, and screen titles; DM Sans (self-hosted variable, 100–1000) for body, labels, inputs, and all line items. Both are pinned by the user's Aioniq direction and subset to latin and latin-ext WOFF2 in `design/fonts/`.

### Hierarchy
- **Balance** (Syne 700, 68px, line-height .95, tracking -.04em): the single "Te quedan hoy" or "Pasaste tu meta por" figure at the top of Today, with a 15px DM Sans "kcal" unit baseline-aligned beside it.
- **Detail figure** (Syne 800, 48px, line-height 1, tracking -.03em): the "Restó" total on the meal detail.
- **Title / Brand** (Syne 700, 22px, line-height 1.15): `sôma` brand lockup, screen titles, and the review total-after figure.
- **Body** (DM Sans 400–600, 15px, line-height 1.4, tabular numerals): ledger food names, form content, `of` line, meal names; amounts use 17px/600 for debits.
- **Small** (DM Sans 400–500, 13px, line-height 1.4): timestamps, units, hints, help copy, macros, toast text.
- **Micro** (DM Sans 400, 12px): per-item macro line and time in meal rows.
- **Column head** (DM Sans 500, 11px, uppercase, tracking .06em): statement column heads (`Comidas`, `Resta · saldo`, `Alimento`, `Porción`, `kcal`).

## Layout

The reference viewport is 360×800 CSS px (Galaxy A12 at 2x), single column, no breakpoints: every screen is designed to fit the phone in portrait. Horizontal padding is 20px (`--pad`). Vertical spacing follows a fixed 4px-based scale: 4, 8, 12, 16, 20, 28, 40px; section rhythm gives more space above a heading than below it.

Each screen is a full-height `main` (`min-height: 100dvh`) with bottom padding that clears the dock (92px + 16px). The topbar sits 20px from the top with a 48px icon button on the right (Today) or left (sub-screens) beside the title. The balance block uses 28px top, 20px bottom padding with a seam below. Ledger rows are a 44px 1fr auto grid (46px with padding), 16px vertical padding, 72px minimum height. Review rows are 1fr 96px 64px, 64px minimum height. The dock is fixed to the bottom with 12px gaps, 16px top and 20px + safe-area bottom padding, over a fade to ground; its buttons are 56px tall.

Meal detail shortens the photo to 16:9 and trims the head padding so the destructive button clears the 800px fold. The notice screens reuse the 4:3 photo above the notice card and the two-button dock. Form fields stack with 20px gaps inside a 20px-padded column.

## Elevation & Depth

The interface is flat. Depth comes from two tonal steps — ground `#0D0D0D` and raised surface `#1A1A1A` — and 1px seams. Panels, cards, inputs, buttons, and ledger rows carry no shadow, blur, or glass.

**Shadow Vocabulary**
- **Toast lift** (`0 8px 24px rgba(0,0,0,.45)`): the only shadow, used on the temporary toast above the dock so it reads as floating over content.

Focus is shown with a 2px `#FF8A47` outline offset 2px, or by changing an input's 1px seam border to `#FF8A47`. Pressed states darken or scale lightly (`.btn:active` scale .98; icon button background `#242424`; primary pressed `#E65300`). Motion is functional: `.line.landing` fades and slides a new debit in with a brief orange wash; the analyzing photo has an orange scan band; skeletons shimmer; all motion collapses to .01ms under `prefers-reduced-motion: reduce`.

## Shapes

Panels and controls share two radii: 10px (`--r-sm`) for inputs, thumbnails, icon buttons, and meal review rows' gram fields; 14px (`--r-md`) for buttons, notice cards, summary cards, the photo frame, and the toast. Thumbnails are 44px square photos with a seam border. The meal photo is a 14px-radius 4:3 frame (16:9 on detail) with a seam border. Nothing is pill-shaped; circles appear only as the 50% spinner and SVG dots. Icons are 20–22px line SVGs with 1.6–1.8 stroke, no fills.

## Components

**Buttons.** All buttons are 56px tall with 14px radius, centered content, 12px gap between icon and label, 20px horizontal padding (unless square), 600 weight at 17px. Primary is solid Signal Orange with Orange Ink text and ink icon (pressed `#E65300`, disabled `#3A2A20` with `#8A7A70` text, no pointer events while loading); secondary is Surface with a seam border and white text; danger is transparent with a seam border and `#FF6B5E` text and icon; square variant is 56px wide and fixed. `.btn:active` scales to .98. Icons appear on capture and confirm actions (`Tomar foto`, `Guardar comida`) and danger.

**Icon button.** 48×48px Surface square with 10px radius and seam border, holding a 20px line icon; pressed background `#242424`. Used top-right for settings and top-left for back/close/cancel, with a Spanish `aria-label`.

**Dock.** Fixed bottom bar with a transparent-to-ground gradient, 16/20px padding plus safe-area inset. One flex primary button fills the row; secondary or square gallery buttons sit beside it. All error states keep the photo on screen and offer `Reintentar` plus `Descartar`; the API-rejection error offers `Abrir Ajustes`.

**Balance block.** Top of Today: a 13px muted label ("Te quedan hoy" / "Pasaste tu meta por"), the 68px Syne figure with its `kcal` unit, a 15px "Llevas X de Y kcal" line with the consumed X in orange, and a one-line macros row (`Proteína`, `Carbos`, `Grasa`) with white values. The empty day and over-goal variants keep the same macros row.

**Ledger line.** A full-width link row (72px min height) with a 44px photo thumb, time (12px muted) over foods (15px, clamped to 2 lines), and a right stack of orange `−kcal` debit over the remaining balance in `#D4D4D4` with a muted "quedaban"/"quedan" qualifier. A 1px seam separates rows; pressed state fills with Surface. A new line lands at the end with the .landing wash.

**Grams input.** The only editable field in the review: a 48px tall Surface box with seam border and 10px radius, numeric input right-aligned 600 weight, muted `g` suffix. Focus-within border turns `#FF8A47`; when the value differs from the estimate, the row gets `.changed`: gram box border `#FF5C00` with a 14% orange wash and the kcal value turns orange until `Guardar comida` is pressed.

**Notice.** Surface card with 14px radius, seam border, 16px padding, a 24px column for a 22px stroke icon in `#D4D4D4`, a 17px/600 title, `#D4D4D4` body copy, and an optional muted `code` line for the raw diagnostic (e.g. `HTTP 400: API key not valid`). Used for missing key (status), no network, API rejection, and unreadable answer (alert).

**Input field.** 52px tall Surface box with 10px radius and seam border, 16px padding, 17px input text, muted suffix/action. The Ajustes key field includes a `Mostrar`/`Ocultar` text button with a 48px minimum hit height. Invalid state changes the border and help text to `#FF6B5E`; placeholder is `#8A8A8A`.

**Toast.** Surface panel above the dock with 14px radius, seam border, the toast-lift shadow, message left and an orange 600-weight action (`Deshacer`) with a 48px hit height, entering with a 250ms fade-and-rise.

## Do's and Don'ts

### Do:
- **Do** keep orange to capture, debit totals, and unsaved corrections only; use `#D4D4D4` for notice icons.
- **Do** render the balance in Syne 700 at 68px with the `kcal` unit in 15px DM Sans beside it.
- **Do** set `font-variant-numeric: tabular-nums` on body text so statement figures align.
- **Do** separate panels and rows with 1px `#2E2E2E` seams and ground/surface tones; keep panels shadow-free.
- **Do** keep every touch target at least 48px tall and keep the primary action in the fixed bottom dock.
- **Do** show the meal photo on every error screen with recovery actions (`Reintentar`, `Descartar`, or `Abrir Ajustes`).
- **Do** write interface copy in Spanish, naming the action and the recovery path.

### Don't:
- **Don't** use orange for errors, warnings, decorative icons, or hover tints; that breaks the Three Jobs Rule.
- **Don't** use progress rings, breakfast/lunch/dinner cards, streaks, badges, or confetti; the form is a running-balance statement.
- **Don't** add shadows, glows, blur, or glassmorphism to panels, cards, buttons, or inputs.
- **Don't** introduce another display face or a second accent color; Syne, DM Sans, and the Aioniq palette are binding.
- **Don't** drop the consumed-of-goal line or the macros row on any Today state.
- **Don't** hide the destructive action half-clipped at the fold; give meal detail enough room to show `Borrar esta comida` in full.
