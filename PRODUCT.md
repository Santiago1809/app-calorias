# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Stack

Tauri 2 Android shell (WebView) with a Leptos UI compiled to WASM; Rust core crate `calorias-core` (domain, Gemini adapter, SQLite log). Sideloaded APK on a Samsung Galaxy A12 (Android 13, 720×1600). Chosen by the user after Dioxus 0.7 could not open the camera on Android.

## Users

One person, the owner and only user. Uses the app equally in two moments: right before eating (plate served, phone in one hand, quick photo and log) and when reviewing the day (how much is eaten against the goal).

## Product Purpose

sôma identifies what is on the plate from a photo and estimates calories and macros, then keeps a daily log against a calorie goal. It exists to replace a paid app (Fitia) with something free and personal. Success: logging a meal takes a photo and one confirmation, and the day's remaining calories are always one glance away.

## Positioning

Personal and free: no account, no subscription, no ads, data stays on the phone; the only external call is the user's own Gemini API key.

## Operating Context

At the table or the counter, often one-handed, sometimes in a dim kitchen or restaurant. Photo from the camera or the gallery. Review moments are short glances during the day or at night.

## Capabilities and Constraints

- Photo → list of foods, each with name (Spanish), estimated grams, kcal, protein, carbs, fat (Gemini API, model configurable, default `gemini-3.5-flash-lite`).
- Speed over precision: the AI estimate is accepted most of the time; correcting grams (nutrients rescale) is the exception, not a mandatory step.
- Daily log by local date, total kcal and macros vs. a single kcal goal; delete a meal.
- Settings: kcal goal, Gemini API key, model.
- Errors to communicate distinctly: no network, API rejection (with Google's message), unreadable answer.
- Out of scope: accounts, cloud sync, macro goals, food database search, barcode scanning, on-device model.
- Undecided: meal types (breakfast/lunch/dinner), history beyond today, charts.

## Brand Commitments

- Name: sôma (lowercase, with the circumflex).
- Binding visual commitments from the user: Aioniq palette (background #0D0D0D, surfaces #1A1A1A, borders #2E2E2E, primary #FF5C00, text #FFFFFF); Syne for titles, DM Sans for body and UI.
- UI copy in Spanish.

## Evidence on Hand

No real meal photos, data, or screenshots yet. App icon placeholder at `assets/icon.svg` (to be replaced). Do not fabricate nutrition data beyond clearly labeled examples.

## Product Principles

1. One photo, one confirmation: the fastest path is the default path.
2. The number that matters is what is left for today.
3. Trust but let me correct: estimates are editable, never hidden.
4. Mine only: nothing leaves the phone except the photo sent to Gemini.

## Accessibility & Inclusion

Readable one-handed on a 6.5" phone, including in low light; large tap targets in the bottom half of the screen.
