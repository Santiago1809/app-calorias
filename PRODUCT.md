# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Stack

Tauri 2 Android shell (WebView) with a Leptos UI compiled to WASM; Rust core crate `calorias-core` (domain, AI adapters, SQLite log). Distributed as a sideloaded APK through GitHub Releases. Chosen by the user after Dioxus 0.7 could not open the camera on Android. The public landing page lives in `landing/`: static HTML and CSS prepared for Vercel.

## Users

Two public audiences of equal weight, both Spanish-speaking (confirmed 2026-12-21):

- People who want to count calories on their Android phone without paying a subscription. They use the app right before eating (plate served, phone in one hand) and when reviewing the day.
- Developers who want to read, build or audit the code.

The owner is also a daily user.

## Product Purpose

sôma identifies what is on the plate from a photo and estimates calories and macros, then keeps a daily log against a calorie goal. It exists to replace a paid app (Fitia) with something free and personal. Success: logging a meal takes a photo and one confirmation, and the day's remaining calories are always one glance away.

## Positioning

Free, with no account, subscription or ads. Meals, weight and routines stay on the phone, with an exportable backup. The user brings their own AI key (Gemini, OpenAI or Anthropic); photos and texts go to that provider for recognition. The code is public on GitHub.

## Operating Context

At the table or the counter, often one-handed, sometimes in a dim kitchen or restaurant. Photo from the camera or the gallery. Review moments are short glances during the day or at night.

## Capabilities and Constraints

- Log a meal from a photo, text, offline dictation or barcode (Open Food Facts); review and correct before saving. Photo result: foods with name, estimated amount (g or ml), kcal, protein, carbs, fat.
- AI provider and model are chosen by the user: Gemini, OpenAI or Anthropic. Without a key there is no AI recognition.
- Each item is marked "Investigado" (with a source link) or "Estimado".
- Speed over precision: the estimate is accepted most of the time; correcting it is the exception.
- Daily balance against a goal (Mifflin-St Jeor plus adaptive expenditure), history, weight and waist progress, home-screen widget, generated gym routine.
- Export and import of all data to a file, with optional password. AI keys are never included.
- Errors to communicate distinctly: no network, API rejection, unreadable answer.
- Android 10 or later. The APK is about 290 MB, is not on Google Play, and is a debug build signed with a local key.
- Out of scope: accounts and cloud sync (deferred), iOS.

## Brand Commitments

- Name: sôma (lowercase, with the circumflex).
- Binding visual commitments from the user: Aioniq palette (background #0D0D0D, surfaces #1A1A1A, borders #2E2E2E, primary #FF5C00, text #FFFFFF); Syne for titles, DM Sans for body and UI.
- UI copy in Spanish.

## Evidence on Hand

Real app screens can be captured from the UI with example data. Example meal: a bandeja paisa photo (CC0, Wilfredo Rodríguez (Wilfredor), Wikimedia Commons). No user counts, testimonials, ratings or accuracy figures exist: never invent them. The code is open source under the MIT license.

## Product Principles

1. One photo, one confirmation: the fastest path is the default path.
2. The number that matters is what is left for today.
3. Trust but let me correct: estimates are editable, never hidden.
4. Your data stays yours: nothing leaves the phone except what is sent to the AI provider you chose, food names or barcodes looked up online, and files you export.

## Accessibility & Inclusion

Readable one-handed on a 6.5" phone, including in low light; large tap targets in the bottom half of the screen.
