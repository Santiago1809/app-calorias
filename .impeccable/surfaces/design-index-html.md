---
version: 1
slug: "design-index-html"
primary_target: "design/index.html"
related_targets: []
---

# Surface: sôma app (Hoy, captura, revisión, ajustes)

Scope: every screen of the Android app (Tauri WebView, 360×800 CSS px, Galaxy A12). Mode: Operate. Audience and job: see PRODUCT.md. Build path: code-led; the design prototype in `design/` is the reference the Leptos UI (T5) reuses, CSS included.

Constraints: pinned palette #0D0D0D / #1A1A1A / #2E2E2E / #FF5C00 / #FFFFFF; Syne titles, DM Sans body/UI; Spanish copy; one-handed, primary actions in the bottom third; review-and-confirm after AI (user choice); avoid gamified, spreadsheet-cold, commercial noise.

Open decisions: meal types, history beyond today, charts (out of this surface).

## Direction contract

THESIS: Today is a statement account. The daily goal is the opening balance, every meal is a debit line with its photo, and the screen leads with the balance left. Refuses the category's progress ring and breakfast/lunch/dinner cards.

OWN-WORLD: Near-black ground, #1A1A1A panels joined by 1px #2E2E2E seams, never shadows. Orange #FF5C00 means only three things: the capture action, a debit amount, and a value you changed and have not saved. Syne carries the balance and screen titles at statement scale; DM Sans tabular figures carry every line.

STORY: Glance at what is left. Tap "Tomar foto", shoot, see the statement preview (foods, grams, kcal, the balance after), fix grams only if wrong, confirm. The new debit lands at the end of the statement with a brief orange wash and the balance updates.

FIRST VIEWPORT: Brand and date at the top with a settings button; the balance "Te quedan hoy" at 68px Syne 700; consumed of goal and macros on one line each; column head Resta · saldo; meal lines with a 44px thumb, time and foods, and a right stack of −kcal in orange over the balance after; a docked orange "Tomar foto" bar plus a gallery button at the bottom.

FORM: Running-balance statement, candidate 3 of 7 grounded directions; seed:039853a10920f172.

FINISH: "unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance"
