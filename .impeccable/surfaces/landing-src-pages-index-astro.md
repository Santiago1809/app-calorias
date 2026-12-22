---
version: 1
slug: "landing-src-pages-index-astro"
primary_target: "landing/src/pages/index.astro"
related_targets: ["landing/src/pages/instalar.astro"]
---

# Surface: landing pública de sôma (/, /instalar)

Scope: `landing/`, an Astro site for Vercel with two pages. Mode: Persuade. Audience: people who want to count calories for free on Android and developers, with equal weight. Job: download the latest APK or open the repository. Proof: real app screens with example data, the CC0 bandeja paisa photo and its cutouts, public code. No invented counts, ratings or accuracy claims. The code is open source under the MIT license.

Constraints: inherits DESIGN.md. Stack asked by the user: Astro, view transitions, GSAP parallax, motion graphics and scroll animation. Download always goes through `/descargar`, which redirects to the current release. Build path: code-led, chosen sketch `.impeccable/mocks/decision/desarmado.html`. Deployment is not authorized yet.

## Direction contract

THESIS: The page takes a real plate apart and lets you subtract it. It refuses the phone-beside-a-headline app page: the food and the balance are the interface.

OWN-WORLD: Near-black ground, photographic food cutouts at large scale, 1px #2E2E2E seams, no shadows or glows. Syne for headlines and balances, DM Sans tabular for lines. Orange marks debits and the download, which is this page's capture action; the close is one full orange field because the whole field is that action.

STORY: Tap foods and watch the balance fall; scroll and see a photo do the same work with no typing; learn it costs nothing, what stays on the phone and what leaves; then download, or read the code.

FIRST VIEWPORT: Six cutouts scattered around the edges, each labelled with name and orange −kcal. Centre column: two-line Syne headline, one supporting line, the 2.400 balance at about 150px, a tray where tapped foods land, and the orange download with the repository button beside it. On phones the foods form a three-column cluster between headline and balance.

FORM: "El plato desarmado", candidate 5 of 7 grounded structures; seed:239fe94ed445a011. Signature interaction: tapped foods fly to the tray with GSAP Flip. Motion grammar: things come apart, get counted, settle. Signature scroll scene: the full-bleed plate shrinks into the real app screen while the balance goes from 1.990 to 545.

FINISH: "unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance"
