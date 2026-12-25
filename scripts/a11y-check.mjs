#!/usr/bin/env node
// Accessibility checker for sôma's built UI (ui/dist), headless Chromium, no network.
// Usage: node scripts/a11y-check.mjs
// Optional env:
//   A11Y_SHOTS_DIR=/tmp/...   capture 360x800 screenshots of visited screens
//   A11Y_SHOT_ONLY=Hoy,...    only save screenshots for those screen names
//   A11Y_ROOT_FONT=200%       apply html { font-size: 200% } before checking
import { spawn } from 'node:child_process';
import { createServer } from 'node:http';
import { mkdirSync, readFileSync, writeFileSync, existsSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const DIST = path.join(ROOT, 'ui', 'dist');
if (!existsSync(path.join(DIST, 'index.html'))) {
  console.error('Falta ui/dist/index.html: ejecuta antes `cd ui && trunk build --release`.');
  process.exit(2);
}

const shotsDir = process.env.A11Y_SHOTS_DIR || '';
const shotOnly = process.env.A11Y_SHOT_ONLY
  ? new Set(process.env.A11Y_SHOT_ONLY.split(',').map((s) => s.trim()).filter(Boolean))
  : null;
const rootFont = process.env.A11Y_ROOT_FONT || '';
if (shotsDir) mkdirSync(shotsDir, { recursive: true });

const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.wasm': 'application/wasm',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.woff2': 'font/woff2',
  '.json': 'application/json',
};

function startServer() {
  const server = createServer((req, res) => {
    try {
      const url = new URL(req.url, 'http://127.0.0.1');
      let rel = decodeURIComponent(url.pathname);
      if (rel === '/' || rel === '') rel = '/index.html';
      const file = path.normalize(path.join(DIST, rel));
      if (!file.startsWith(DIST) || !existsSync(file)) {
        res.writeHead(404);
        res.end('not found');
        return;
      }
      const ext = path.extname(file);
      res.writeHead(200, { 'content-type': MIME[ext] || 'application/octet-stream' });
      res.end(readFileSync(file));
    } catch (err) {
      res.writeHead(500);
      res.end(String(err));
    }
  });
  return new Promise((resolve) => {
    server.listen(0, '127.0.0.1', () => {
      const { port } = server.address();
      resolve({ server, port });
    });
  });
}

function mockScript() {
  (function () {
    const params = new URLSearchParams(location.search);
    const scenario = params.get('scenario') || 'default';
    // `weekday` (0 = Monday) moves the clock back to that day, so results never depend on today.
    const weekday = params.get('weekday');
    if (weekday !== null) {
      const RealDate = Date;
      const back = (((new RealDate().getDay() + 6) % 7) - Number(weekday) + 7) % 7;
      const shift = back * 86400000;
      window.Date = class extends RealDate {
        constructor(...args) {
          if (args.length) super(...args);
          else super(RealDate.now() - shift);
        }
        static now() {
          return RealDate.now() - shift;
        }
      };
    }
    const deletedKeyProviders = new Set();
    const delay = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
    const pad = (n) => String(n).padStart(2, '0');
    const d = new Date();
    const todayYmd = d.getFullYear() + '-' + pad(d.getMonth() + 1) + '-' + pad(d.getDate());
    const now = Math.floor(Date.now() / 1000);
    const ymdOffset = (offset) => {
      const x = new Date(d.getFullYear(), d.getMonth(), d.getDate() + offset);
      return x.getFullYear() + '-' + pad(x.getMonth() + 1) + '-' + pad(x.getDate());
    };
    const historyReportFor = (range) => {
      const daysCount =
        range === '7' ? 7 : range === '30' ? 30 : range === '90' ? 90 : range === 'all' || range === 'todo' ? 20 : 14;
      const empty = scenario === 'hist-empty';
      const days = [];
      let daysInGoal = 0;
      let daysOver = 0;
      let loggedSum = 0;
      let loggedCount = 0;
      for (let idx = 0; idx < daysCount; idx++) {
        const offset = idx - (daysCount - 1);
        const date = ymdOffset(offset);
        const noLog = empty || idx % 5 === 2;
        const goal = 2000;
        if (noLog) {
          days.push({ date, kcal: null, goal_kcal: goal, status: { kind: 'no_log' } });
          continue;
        }
        const kcal = 1700 + ((idx * 137) % 800);
        const over = kcal > goal;
        if (over) {
          daysOver += 1;
          days.push({ date, kcal, goal_kcal: goal, status: { kind: 'over', excess_kcal: kcal - goal } });
        } else {
          daysInGoal += 1;
          days.push({ date, kcal, goal_kcal: goal, status: { kind: 'in_goal' } });
        }
        loggedSum += kcal;
        loggedCount += 1;
      }
      let streak = 0;
      for (let i = days.length - 1; i >= 0; i--) {
        if (days[i].status.kind !== 'in_goal') break;
        streak += 1;
      }
      return {
        range: range === 'todo' ? 'all' : range || '14',
        days,
        days_in_goal: daysInGoal,
        days_over: daysOver,
        average_kcal: loggedCount > 0 ? loggedSum / loggedCount : null,
        streak_days: streak,
      };
    };
    const smallPhoto =
      'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAusB9Wl2nWQAAAAASUVORK5CYII=';
    const s40ProductPhoto =
      'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==';
    window.__smallPhoto = smallPhoto;
    window.__productPhoto = s40ProductPhoto;
    let largePhotoCache = '';
    const largeJpegPhoto = () => {
      if (largePhotoCache) return largePhotoCache;
      const canvas = document.createElement('canvas');
      canvas.width = 1200;
      canvas.height = 900;
      const g = canvas.getContext('2d');
      const grad = g.createLinearGradient(0, 0, 1200, 900);
      grad.addColorStop(0, '#334155');
      grad.addColorStop(1, '#f97316');
      g.fillStyle = grad;
      g.fillRect(0, 0, 1200, 900);
      g.fillStyle = '#ffffff';
      g.font = 'bold 120px sans-serif';
      g.fillText('REF', 470, 490);
      largePhotoCache = canvas.toDataURL('image/jpeg', 0.85);
      return largePhotoCache;
    };
    const nut = (kcal, protein_g, carbs_g, fat_g) => ({ kcal, protein_g, carbs_g, fat_g });
    let latestSafety = null;
    const cloudPhraseWords = [
      'abeja', 'barco', 'cielo', 'dedo', 'eco', 'farol', 'gato', 'hielo',
      'isla', 'jabón', 'lápiz', 'mano', 'nube', 'oveja', 'pan', 'queso',
      'río', 'sol', 'taza', 'uva', 'vaso', 'yate', 'zorro', 'árbol',
    ];
    const cloudLinked = (email, extra = {}) => ({
      available: true,
      state: 'linked',
      email,
      syncing: false,
      last_sync_ms: Date.now() - 25 * 60 * 1000,
      error: null,
      skipped: 0,
      ...extra,
    });
    let cloudData = { available: false, state: 'off', email: null, syncing: false, last_sync_ms: null, error: null, skipped: 0 };
    if (scenario.startsWith('cloud')) {
      latestSafety = 'soma-seguridad-1700000000.soma';
      if (scenario === 'cloud-linked' || scenario === 'cloud-logout' || scenario === 'cloud-delete' || scenario === 'cloud-delete-error' || scenario === 'cloud-linked-data' || scenario === 'cloud-sync-slow' || scenario === 'cloud-sync-error' || scenario === 'cloud-signout-error') {
        cloudData = cloudLinked('correo@ejemplo.com');
      } else if (scenario === 'cloud-linked-long') {
        cloudData = cloudLinked('una-persona-con-un-correo-de-direccion-muy-larga-para-probar-ajustes@subdominio-ejemplo-muy-largo.example.com');
      } else if (scenario === 'cloud-syncing') {
        cloudData = cloudLinked('correo@ejemplo.com', { syncing: true });
      } else if (scenario === 'cloud-offline') {
        cloudData = cloudLinked('correo@ejemplo.com', { error: 'Sin conexión' });
      } else if (scenario === 'cloud-backend-error') {
        cloudData = cloudLinked('correo@ejemplo.com', { error: 'El servidor no respondió. Inténtalo más tarde.' });
      } else if (scenario === 'cloud-skipped') {
        cloudData = cloudLinked('correo@ejemplo.com', { skipped: 4 });
      } else if (scenario === 'cloud-signedout') {
        cloudData = { available: true, state: 'signed_out', email: 'correo@ejemplo.com', syncing: false, last_sync_ms: null, error: null, skipped: 0 };
      } else if (scenario === 'cloud-signedout-long') {
        cloudData = { available: true, state: 'signed_out', email: 'una-persona-con-un-correo-de-direccion-muy-larga@subdominio-ejemplo-muy-largo.example.com', syncing: false, last_sync_ms: null, error: null, skipped: 0 };
      } else {
        cloudData = { available: true, state: 'off', email: null, syncing: false, last_sync_ms: null, error: null, skipped: 0 };
      }
    }
    const freeAiAvailable = scenario.startsWith('free-ai') && scenario !== 'free-ai-closed';
    let freeAiActive = scenario === 'free-ai-active' || scenario === 'free-ai-deactivate-error';
    window.__freeAiCalls = [];
    window.__cloudCalls = [];
    window.__tutorialCalls = [];
    window.__settingsCalls = [];
    window.__sawHoyBeforeTutorial = false;
    window.__tutorialSeen = false;
    try {
      const tutorialObserver = new MutationObserver(() => {
        const h = document.querySelector('main h1');
        if (!h) return;
        const text = (h.textContent || '').trim();
        if (
          text.includes('Tómale foto') ||
          text.includes('Cuatro formas') ||
          text.includes('Consigue tu clave') ||
          text.includes('Tu meta del día')
        ) {
          window.__tutorialSeen = true;
        } else if (text === 'Hoy' && !window.__tutorialSeen) {
          window.__sawHoyBeforeTutorial = true;
        }
      });
      tutorialObserver.observe(document, { childList: true, subtree: true, characterData: true });
    } catch (_) {}
    const tutorialStatusFor = () => {
      if (scenario === 'tutorial-resume') return { show: true, step: 2, has_ai_ready: false };
      if (scenario === 'tutorial-step4') return { show: true, step: 4, has_ai_ready: false };
      if (scenario === 'tutorial-other' || scenario.startsWith('tutorial-key-')) {
        return { show: true, step: 3, has_ai_ready: false };
      }
      if (scenario === 'tutorial' || scenario === 'tutorial-update') {
        return { show: true, step: 1, has_ai_ready: false };
      }
      return { show: false, step: 0, has_ai_ready: false };
    };
    const realMediaDevices = navigator.mediaDevices;
    const realGetUserMedia =
      realMediaDevices && realMediaDevices.getUserMedia
        ? realMediaDevices.getUserMedia.bind(realMediaDevices)
        : null;
    window.__dictationCalls = { transcribe: 0, cancel: 0, lastRate: null, lastPcmLen: 0 };

    const baseVoiceModel = (extra) => ({
      id: 'moonshine-base-es-q',
      name: 'Moonshine base (español)',
      description: 'Recomendado. Solo español y cuantizado (~50 MB): rápido y con muy buena exactitud en las pruebas medidas.',
      language: 'es',
      size_bytes: 50846902,
      engine_type: 'moonshine',
      recommended: true,
      experimental: false,
      state: 'not_installed',
      progress: null,
      selected: false,
      ...extra,
    });
    let voiceModels = [];
    if (scenario.startsWith('dictation-')) {
      voiceModels = [baseVoiceModel({ state: 'installed', selected: true })];
    } else if (scenario === 'voz-list') {
      voiceModels = [
        {
          id: 'moonshine',
          name: 'Moonshine español',
          description: 'Rápido y muy preciso en español. 51 MB.',
          language: 'es',
          size_bytes: 51_000_000,
          engine_type: 'moonshine',
          recommended: true,
          experimental: false,
          state: 'installed',
          progress: null,
          selected: true,
        },
        {
          id: 'whisper',
          name: 'Whisper small',
          description: 'Más pesado y lento. Útil si prefieres Whisper. 640 MB.',
          language: 'es',
          size_bytes: 639_000_000,
          engine_type: 'whisper',
          recommended: false,
          experimental: false,
          state: 'downloading',
          progress: 42,
          selected: false,
        },
        {
          id: 'tiny',
          name: 'Whisper tiny',
          description: 'Ligero y rápido, menos preciso.',
          language: 'es',
          size_bytes: 75_000_000,
          engine_type: 'whisper',
          recommended: false,
          experimental: false,
          state: 'installed',
          progress: null,
          selected: false,
        },
        {
          id: 'parakeet',
          name: 'Parakeet v3',
          description: 'Muy preciso pero muy pesado: puede no caber en la memoria de tu teléfono. 488 MB.',
          language: 'es',
          size_bytes: 488_000_000,
          engine_type: 'transducer',
          recommended: false,
          experimental: true,
          state: 'not_installed',
          progress: null,
          selected: false,
        },
      ];
    } else if (scenario.startsWith('voz-')) {
      voiceModels = [
        {
          id: 'moonshine',
          name: 'Moonshine español',
          description: 'Rápido y muy preciso en español. 51 MB.',
          language: 'es',
          size_bytes: 51_000_000,
          engine_type: 'moonshine',
          recommended: true,
          experimental: false,
          state: 'installed',
          progress: null,
          selected: true,
        },
      ];
    }

    const longName = (
      'Chocolate negro 85 % cacao con almendras enteras y trozos de avellana ' +
      'origen Ecuador edición especial familiar 250 g ' +
      'sin gluten sin lactosa sin azúcares añadidos'
    ).slice(0, 200);

    const defaultMeals = [
      {
        id: 1,
        eaten_at_unix: now - 4 * 3600,
        photo: smallPhoto,
        items: [
          { name: 'Arroz con pollo', grams: 300, unit: 'g', nutrients: nut(455, 35, 45, 12) },
        ],
        totals: nut(455, 35, 45, 12),
      },
      {
        id: 2,
        eaten_at_unix: now - 3600,
        photo: null,
        items: [
          {
            name: 'Batido de frutos rojos con yogur griego, sin azúcar, en un vaso de 250 mililitros',
            grams: 250,
            unit: 'ml',
            nutrients: nut(410, 20, 45, 18),
          },
        ],
        totals: nut(410, 20, 45, 18),
      },
    ];

    function todayFor() {
      const base = {
        goal_kcal: 2000,
        consumed: nut(865, 55, 90, 30),
        remaining_kcal: 1135,
        has_api_key: true,
        has_plan: true,
        meals: defaultMeals,
      };
      if (scenario === 'vacio') {
        return {
          ...base,
          consumed: nut(0, 0, 0, 0),
          remaining_kcal: 2000,
          meals: [],
        };
      }
      if (scenario === 'primera') return { ...base, has_api_key: false };
      if (scenario === 'sin-plan') return { ...base, has_plan: false };
      if (scenario === 'sin-plan-excedido') {
        return {
          ...base,
          has_plan: false,
          consumed: nut(2500, 130, 280, 90),
          remaining_kcal: -500,
        };
      }
      if (scenario === 'excedido') {
        return {
          ...base,
          consumed: nut(2500, 130, 280, 90),
          remaining_kcal: -500,
        };
      }
      if (scenario === 'free-ai-closed') {
        return {
          ...base,
          has_api_key: false,
          provider: 'gemini',
          free_ai_available: false,
          free_ai_active: false,
        };
      }
      if (scenario.startsWith('free-ai')) {
        return {
          ...base,
          has_api_key: freeAiAvailable ? freeAiActive : base.has_api_key,
          provider: freeAiAvailable ? 'soma' : base.provider,
          free_ai_available: freeAiAvailable,
          free_ai_active: freeAiAvailable && freeAiActive,
        };
      }
      if (scenario === 'rutina-nokey') {
        return { ...base, has_api_key: false };
      }
      if (scenario === 'detail-ml') {
        return {
          ...base,
          meals: [
            {
              id: 7,
              eaten_at_unix: now - 3600,
              photo: smallPhoto,
              items: [
                { name: 'Agua', grams: 250, unit: 'ml', nutrients: nut(0, 0, 0, 0) },
                { name: 'Arroz', grams: 300, unit: 'g', nutrients: nut(390, 7, 85, 1) },
              ],
              totals: nut(390, 7, 85, 1),
            },
          ],
        };
      }
      return base;
    }

    const measurements = [
      { date: '2026-12-01', weight_kg: 84, waist_cm: 94, neck_cm: 38, hip_cm: null },
      { date: '2026-12-10', weight_kg: 83.2, waist_cm: 93, neck_cm: 38, hip_cm: null },
      { date: '2026-12-17', weight_kg: 82.5, waist_cm: 92, neck_cm: 38, hip_cm: null },
    ];
    if (scenario === 'sin-opcionales') {
      for (const m of measurements) {
        m.neck_cm = null;
        m.hip_cm = null;
      }
    }
    const overview = {
      profile: {
        sex: 'male',
        birth_date: '1990-05-15',
        height_cm: 175,
        activity_level: 'moderate',
        goal: 'lose',
        pace_kg_per_week: 0.5,
        target_weight_kg: 75,
      },
      latest_measurement: measurements[2],
      measurements,
      progress: {
        first_measurement: measurements[0],
        latest_measurement: measurements[2],
        weight_change_kg: -1.5,
        waist_change_cm: -2,
        average_weekly_weight_change_kg: -0.35,
        days_between: 16,
        measurements_count: 3,
      },
      plan: {
        goal: 'lose',
        target_kcal: 1900,
        bmr_kcal: 1750,
        activity_factor: 1.55,
        tdee_kcal: 2712.5,
        tdee_formula: 2712.5,
        tdee_observed: 2620,
        adaptive_confidence: 0.72,
        adaptive_days: 28,
        applied_daily_adjustment_kcal: 550,
        adjusted: false,
        cap_applied: false,
        floor_applied: false,
        safety_floor_kcal: 1500,
        weeks_to_target: 15,
        bmi: 26.9,
        bmi_category: 'overweight',
        waist_to_height_ratio: 0.5257,
        waist_to_height_category: 'elevated',
        body_fat_percent: 22.4,
      },
      fallback_goal_kcal: 2000,
    };
    if (scenario === 'sin-plan' || scenario === 'sin-plan-excedido') {
      overview.profile = null;
      overview.plan = null;
      overview.latest_measurement = null;
      overview.measurements = [];
      overview.progress = null;
    }
    if (scenario === 'adaptive-off') {
      overview.plan.tdee_kcal = overview.plan.tdee_formula;
      overview.plan.tdee_observed = null;
      overview.plan.adaptive_confidence = 0;
      overview.plan.adaptive_days = 0;
    }

    const machineLongName =
      'Máquina de remo profesional con asiento deslizante, respaldo ajustable y pantalla de entrenamiento';
    const prefs = {
      days_per_week: scenario === 'rutina-mobile-ancha' ? 6 : 4,
      level: 'intermediate',
      session_minutes: scenario === 'rutina-90' ? 90 : 60,
      equipment: 'full_gym',
      limitations: null,
      machines:
        scenario === 'rutina-maquinas-lista'
          ? ['Prensa de piernas', machineLongName]
          : scenario === 'rutina-maquinas-error'
            ? ['Prensa de piernas']
            : [],
    };

    function routineFor(name) {
      if (scenario === 'rutina-mobile-ancha') {
        const baseNames = [
          'Press de banca con barra y pausa de dos segundos en el pecho',
          'Remo con barra agarre prono y tirón hasta el abdomen',
          'Sentadilla búlgara con mancuernas y torso ligeramente inclinado',
          'Peso muerto rumano con barra y extensión completa de cadera',
          'Press militar de pie con mancuernas y core activado',
          'Plancha lateral con elevación de cadera y pies apoyados',
        ];
        const days = Array.from({ length: 6 }, (_, dayIndex) => ({
          label: `Día ${dayIndex + 1} · Sesión larga de fuerza y movilidad`,
          focus: dayIndex % 2 === 0 ? 'Tren superior y espalda' : 'Tren inferior y core',
          warmup: '5 minutos de bicicleta y movilidad de hombros',
          exercises: baseNames.map((baseName, exerciseIndex) => ({
            name: `${baseName} (día ${dayIndex + 1}, bloque ${exerciseIndex + 1})`,
            sets: 3,
            reps: '10-12',
            kind: 'strength',
            reference_id: `ancho-${dayIndex}-${exerciseIndex}`,
            rest_seconds: 90,
            notes: 'Sube 2,5 kg cuando completes todas las series con técnica limpia.',
          })),
        }));
        return {
          routine: {
            name,
            summary: 'Seis días para perder grasa manteniendo fuerza con sesiones completas.',
            goal: 'lose',
            days_per_week: 6,
            days,
            progression: 'Añade 2,5 kg cuando completes 4 series de 10 repeticiones.',
            notes: 'Descansa 60 segundos entre series.',
          },
          preferences: prefs,
          generated_at: '2026-12-18',
        };
      }
      const noRefs = scenario === 'rutina-sin-refs' || scenario === 'rutina-resolve-fail';
      const withRef = (id) => (noRefs ? {} : { reference_id: id });
      return {
        routine: {
          name,
          summary: 'Cuatro días para perder grasa manteniendo fuerza.',
          goal: 'lose',
          days_per_week: 4,
          days: [
            {
              label: 'Día 1 · Tren superior',
              focus: 'Empuje',
              warmup: '5 minutos de bicicleta y movilidad de hombros',
              exercises:
                scenario === 'rutina-sin-peso'
                  ? [
                      {
                        name: 'Bicicleta estática',
                        sets: 1,
                        reps: '45',
                        kind: 'cardio',
                        ...withRef('bicicleta-estatica'),
                        rest_seconds: 0,
                        notes: null,
                      },
                      {
                        name: 'Caminadora',
                        sets: 1,
                        reps: '15 min',
                        kind: 'cardio',
                        ...withRef('caminadora'),
                        rest_seconds: 0,
                        notes: null,
                      },
                      {
                        name: 'Estiramiento de isquiotibiales',
                        sets: 1,
                        reps: '30 s',
                        kind: 'mobility',
                        ...withRef('estiramiento-isquiotibiales'),
                        rest_seconds: 0,
                        notes: null,
                      },
                      {
                        name: 'Puente de glúteos',
                        sets: 3,
                        reps: '12',
                        kind: 'bodyweight',
                        ...withRef('puente-gluteos'),
                        rest_seconds: 60,
                        notes: null,
                      },
                      {
                        name: 'Press banca',
                        sets: 4,
                        reps: '10',
                        kind: 'strength',
                        ...withRef('press-banca'),
                        rest_seconds: 60,
                        notes: 'Sube 2,5 kg cuando completes todas las series.',
                      },
                    ]
                  : [
                      {
                        name: 'Press banca',
                        sets: 4,
                        reps: '10',
                        ...withRef('press-banca'),
                        rest_seconds: 60,
                        notes: 'Sube 2,5 kg cuando completes todas las series.',
                      },
                      {
                        name: 'Press militar',
                        sets: 3,
                        reps: '8-10',
                        ...withRef('press-militar'),
                        rest_seconds: 75,
                        notes: null,
                      },
                      {
                        name: 'Plancha',
                        sets: 1,
                        reps: '30 segundos',
                        ...withRef('plancha'),
                        rest_seconds: 45,
                        notes: 'Mantén la espalda recta.',
                      },
                    ],
            },
            {
              label: 'Día 2 · Tren inferior',
              focus: 'Piernas',
              warmup: '8 minutos de caminata rápida',
              exercises: [
                {
                  name: 'Sentadilla',
                  sets: 4,
                  reps: '10',
                  ...withRef('sentadilla'),
                  rest_seconds: 90,
                  notes: null,
                },
              ],
            },
            {
              label: 'Día 3 · Tren superior',
              focus: 'Tirón',
              warmup: '10 círculos de brazos',
              exercises: [
                { name: 'Remo con barra', sets: 4, reps: '10', ...withRef('remo-barra'), rest_seconds: 75, notes: null },
              ],
            },
            {
              label: 'Día 4 · Cuerpo completo',
              focus: 'Mixto',
              warmup: '5 minutos de salto de cuerda',
              exercises: [{ name: 'Peso muerto', sets: 3, reps: '8', ...withRef('peso-muerto'), rest_seconds: 120, notes: null }],
            },
          ],
          progression: 'Añade 2,5 kg cuando completes 4 series de 10 repeticiones.',
          notes: 'Descansa 60 segundos entre series.',
        },
        preferences: prefs,
        generated_at: '2026-12-18',
      };
    }

    function routineState() {
      const empty = scenario === 'rutina-empty';
      const noKey = scenario === 'rutina-nokey';
      const noPlan = scenario === 'rutina-noplan';
      return {
        record: empty ? null : routineFor('Full body en casa'),
        preferences: prefs,
        corrupt_message: null,
        has_api_key: !noKey,
        can_generate: !noKey && !noPlan,
      };
    }

    function routineLog() {
      return {
        date: todayYmd,
        logs: [
          { date: todayYmd, day_index: 0, exercise_name: 'Press banca', kg: 40, sets_mask: 3 },
        ],
        last_loads: [
          {
            day_index: 0,
            exercise_name: 'Press banca',
            normalized_name: 'press banca',
            last: { kg: 40, date: '2026-12-15' },
          },
        ],
      };
    }

    function productFor() {
      const base = {
        barcode: '7702004003508',
        per_100g: nut(455, 8, 42, 28),
        serving_g: 30,
        package_g: 100,
        unit: 'g',
        image_data_url: scenario.startsWith('s40') ? s40ProductPhoto : smallPhoto,
      };
      if (scenario === 'product-long') {
        return {
          status: 'found',
          product: { ...base, name: longName, brand: 'Marca Larga' },
          from_cache: false,
          stale: false,
          source: 'openfoodfacts',
        };
      }
      if (scenario === 'product-plain') {
        return {
          status: 'found',
          product: {
            ...base,
            name: 'Avena en hojuelas',
            brand: 'Granja',
            image_data_url: null,
            per_100g: nut(389, 13.2, 66.3, 6.9),
          },
          from_cache: true,
          stale: false,
          source: 'openfoodfacts',
        };
      }
      if (scenario === 'product-liquid') {
        return {
          status: 'found',
          product: {
            ...base,
            name: 'Jugo de naranja',
            brand: 'Frutas',
            per_100g: nut(45, 0.7, 10.4, 0.2),
            serving_g: 250,
            package_g: 1000,
            unit: 'ml',
            image_data_url: null,
          },
          from_cache: false,
          stale: false,
          source: 'openfoodfacts',
        };
      }
      if (scenario === 'product-missing' || scenario === 'product-404' || scenario === 'label-slow') {
        return {
          status: 'not_found',
          product: null,
          from_cache: false,
          stale: false,
          source: 'openfoodfacts',
        };
      }
      if (scenario === 'product-custom') {
        return {
          status: 'found',
          product: { ...base, name: 'Chocolate', brand: 'Marca' },
          from_cache: false,
          stale: false,
          source: 'custom',
        };
      }
      if (scenario === 'product-without') {
        return {
          status: 'without_nutrition',
          product: {
            barcode: '7702004003508',
            name: 'Cerveza colombiana',
            brand: 'Aguila',
            per_100g: null,
            serving_g: null,
            package_g: null,
            unit: 'g',
            image_data_url: null,
          },
          from_cache: false,
          stale: false,
          source: 'openfoodfacts',
        };
      }
      return {
        status: 'found',
        product: { ...base, name: 'Chocolate', brand: 'Marca' },
        from_cache: false,
        stale: false,
        source: 'openfoodfacts',
      };
    }

    async function invoke(cmd, args) {
      const p = args && args.payload ? args.payload : {};
      switch (cmd) {
        case 'load_today':
          window.__loadTodayCalls = (window.__loadTodayCalls || 0) + 1;
          return todayFor();
        case 'load_settings': {
          const openaiActive = scenario === 'provider-openai';
          const fallback = scenario === 'model-fallback';
          const gemini = {
            provider: 'gemini',
            label: 'Gemini',
            has_api_key: !deletedKeyProviders.has('gemini'),
            model: fallback ? 'gemini-3.5-flash-lite' : 'gemini-3.5-flash-lite',
            models: [
              { id: 'gemini-3.5-flash-lite', label: 'Gemini 3.5 Flash Lite' },
              { id: 'gemini-3.5-flash', label: 'Gemini 3.5 Flash' },
              { id: 'gemini-3.1-pro', label: 'Gemini 3.1 Pro' },
            ],
            model_notice: fallback
              ? 'El modelo guardado ya no está disponible. Se usó el modelo predeterminado.'
              : null,
            web_research_supported: true,
          };
          const openai = {
            provider: 'openai',
            label: 'OpenAI',
            has_api_key: openaiActive && !deletedKeyProviders.has('openai'),
            model: 'gpt-6-luna',
            models: [
              { id: 'gpt-6-luna', label: 'GPT-6 Luna' },
              { id: 'gpt-6.1-terra', label: 'GPT-6.1 Terra' },
              { id: 'gpt-6.2-sol', label: 'GPT-6.2 Sol' },
            ],
            model_notice: null,
            web_research_supported: false,
          };
          const anthropic = {
            provider: 'anthropic',
            label: 'Anthropic',
            has_api_key: !deletedKeyProviders.has('anthropic') && scenario === 'provider-anthropic',
            model: 'claude-sonnet-5-5',
            models: [
              { id: 'claude-opus-5-5', label: 'Claude Opus 5.5' },
              { id: 'claude-sonnet-5-5', label: 'Claude Sonnet 5.5' },
              { id: 'claude-haiku-5-5', label: 'Claude Haiku 5.5' },
            ],
            model_notice: null,
            web_research_supported: false,
          };
          if (freeAiAvailable) {
            const soma = {
              provider: 'soma',
              label: 'IA gratis de sôma',
              has_api_key: freeAiActive,
              model: '',
              models: [],
              model_notice: null,
              web_research_supported: false,
            };
            return {
              provider: 'soma',
              has_api_key: freeAiActive,
              model: '',
              models: [],
              model_notice: null,
              adaptive: scenario !== 'adaptive-off',
              web_research: scenario !== 'research-off',
              web_research_supported: false,
              providers: [soma, gemini, openai, anthropic],
            };
          }
          const current = openaiActive ? openai : gemini;
          return {
            provider: current.provider,
            has_api_key: current.has_api_key,
            model: current.model,
            models: current.models,
            model_notice: current.model_notice,
            adaptive: scenario !== 'adaptive-off',
            web_research: scenario !== 'research-off',
            web_research_supported: current.web_research_supported,
            providers: [gemini, openai, anthropic],
          };
        }
        case 'save_settings':
          window.__settingsCalls.push({ provider: p.provider, api_key: p.api_key, model: p.model });
          return null;
        case 'delete_ai_key': {
          window.__deletedAiKeys = window.__deletedAiKeys || [];
          window.__deletedAiKeys.push(p.provider);
          deletedKeyProviders.add(p.provider);
          return null;
        }
        case 'refresh_ai_models': {
          if (scenario === 'models-refresh-error') {
            throw 'HTTP 401: El proveedor rechazó la clave.';
          }
          if (p.provider === 'openai') {
            return {
              provider: 'openai',
              models: [
                { id: 'gpt-6.1-terra', label: 'GPT-6.1 Terra' },
                { id: 'gpt-6.2-sol', label: 'GPT-6.2 Sol' },
              ],
              model: scenario === 'model-fallback' ? 'gpt-6-luna' : 'gpt-6.1-terra',
              model_notice: scenario === 'model-fallback'
                ? 'El modelo guardado ya no está disponible. Se usó el modelo predeterminado.'
                : null,
            };
          }
          return {
            provider: p.provider || 'gemini',
            models: [
              { id: 'gemini-3.5-flash-lite', label: 'Gemini 3.5 Flash Lite' },
              { id: 'gemini-3.5-flash', label: 'Gemini 3.5 Flash' },
            ],
            model: 'gemini-3.5-flash-lite',
            model_notice: null,
          };
        }
        case 'load_plan_overview':
        case 'save_plan':
        case 'save_measurement':
          return overview;
        case 'load_history':
          return historyReportFor(p.range);
        case 'load_weight_series': {
          const range = p.range || '30';
          const list = range === '30' ? measurements.slice(1) : measurements;
          return {
            range,
            measurements: list,
            progress: list.length
              ? {
                  first_measurement: list[0],
                  latest_measurement: list[list.length - 1],
                  weight_change_kg: list[list.length - 1].weight_kg - list[0].weight_kg,
                  waist_change_cm: -2,
                  average_weekly_weight_change_kg: -0.35,
                  days_between: 16,
                  measurements_count: list.length,
                }
              : null,
          };
        }
        case 'app_version':
          return '0.4.2';
        case 'check_update':
          if (scenario === 'update' || scenario === 'update-slow' || scenario === 'tutorial-update') {
            return {
              current_version: '0.4.2',
              latest_version: '0.4.3',
              available: true,
              notes: 'Nuevo: Widget con racha semanal.\nMejoras: Registro más rápido.\nArreglos: Fecha de medición corregida.',
              size_bytes: 12345678,
              apk_url: 'https://example.invalid/soma-0.4.3.apk',
            };
          }
          return {
            current_version: '0.4.2',
            latest_version: '0.4.2',
            available: false,
            notes: null,
            size_bytes: null,
            apk_url: '',
          };
        case 'load_routine':
          return routineState();
        case 'load_routine_log':
          return routineLog();
        case 'generate_routine':
          await delay(scenario === 'routine-slow' ? 1600 : 250);
          return routineFor('Rutina nueva de prueba');
        case 'save_routine':
          return p.record;
        case 'recognize_machines': {
          const images = Array.isArray(p.images) ? p.images : [];
          window.__recognizeMachinesCalls = window.__recognizeMachinesCalls || [];
          window.__recognizeMachinesCalls.push({ count: images.length });
          if (scenario === 'rutina-maquinas-cargando') {
            await delay(1800);
            return ['Polea alta'];
          }
          if (scenario === 'rutina-maquinas-error') {
            await delay(120);
            if (window.__recognizeMachinesCalls.length === 1) {
              throw { kind: 'api', message: 'HTTP 429: saturado' };
            }
            return ['Polea alta', 'Prensa de piernas'];
          }
          if (scenario === 'rutina-maquinas-sin-resultados') {
            await delay(150);
            return [];
          }
          await delay(150);
          return ['Polea alta', 'Mancuernas'];
        }
        case 'resolve_routine_references':
          window.__resolveRoutineCalls = (window.__resolveRoutineCalls || 0) + 1;
          if (scenario === 'rutina-resolve-fail') {
            throw { kind: 'network', message: 'Sin conexión' };
          }
          await delay(40);
          {
            const state = routineState();
            const record = state.record;
            if (record) {
              let index = 0;
              for (const day of record.routine.days) {
                for (const exercise of day.exercises) {
                  if (!exercise.reference_id) exercise.reference_id = 'resolved-' + ++index;
                }
              }
            }
            return record;
          }
        case 'exercise_image':
          window.__exerciseImageCalls = window.__exerciseImageCalls || [];
          window.__exerciseImageCalls.push({ reference_id: p.reference_id, frame: p.frame });
          if (scenario === 'rutina-imagenes-offline') {
            throw { kind: 'network', message: 'Sin conexión' };
          }
          await delay(15);
          return {
            reference_id: p.reference_id,
            frame: p.frame,
            data_url: scenario === 'rutina-mobile-ancha' ? largeJpegPhoto() : smallPhoto,
          };
        case 'save_exercise_log':
          return {
            date: p.date,
            day_index: p.day_index,
            exercise_name: p.exercise_name,
            kg: p.kg,
            sets_mask: p.sets_mask,
          };
        case 'analyze_text':
        case 'analyze_photo':
          if (scenario === 'analyze-network') throw { kind: 'network', message: 'Sin conexión' };
          if (scenario === 's40-nokey') throw { kind: 'missingKey', message: 'Falta la clave' };
          if (scenario === 's40-error') throw { kind: 'network', message: 'Sin conexión' };
          if (scenario === 's40-api') {
            throw { kind: 'api', message: 'API key not valid. Please pass a valid API key.' };
          }
          if (scenario === 's40-bad') {
            throw { kind: 'badResponse', message: 'Respuesta sin alimentos' };
          }
          if (scenario === 'analyze-api') {
            throw { kind: 'api', message: 'API key not valid. Please pass a valid API key.' };
          }
          if (scenario === 'analyze-bad') {
            throw { kind: 'badResponse', message: 'Respuesta sin alimentos' };
          }
          await delay(scenario === 'analyze-slow' ? 2000 : scenario === 's40-slow' ? 1400 : 700);
          const sourced = (item, source) =>
            scenario === 'research-off' ? item : { ...item, source };
          if (scenario === 'analyze-mixed') {
            return [
              sourced(
                { name: 'Agua', grams: 250, unit: 'ml', nutrients: nut(0, 0, 0, 0) },
                { kind: 'researched', title: 'Tabla del agua', url: 'https://example.org/agua' },
              ),
              sourced(
                { name: 'Arroz', grams: 300, unit: 'g', nutrients: nut(390, 7, 85, 1) },
                { kind: 'estimated' },
              ),
            ];
          }
          return [
            sourced(
              { name: 'Arroz con pollo', grams: 300, unit: 'g', nutrients: nut(455, 35, 45, 12) },
              { kind: 'researched', title: 'Tabla nutricional', url: 'https://example.org/arroz' },
            ),
            sourced(
              { name: 'Ensalada', grams: 120, unit: 'g', nutrients: nut(80, 2, 8, 5) },
              { kind: 'estimated' },
            ),
          ];
        case 'lookup_barcode':
          await delay(scenario === 'lookup-slow' ? 2000 : 350);
          if (scenario === 'lookup-error') throw 'No hay conexión con Open Food Facts.';
          window.__s40LookupCalls = (window.__s40LookupCalls || 0) + 1;
          if (scenario === 's40-404-second' && window.__s40LookupCalls > 1) {
            return {
              status: 'not_found',
              product: null,
              from_cache: false,
              stale: false,
              source: 'openfoodfacts',
            };
          }
          return productFor();
        case 'decode_barcode_image':
          throw { kind: 'noBarcode', message: 'No se detectó un código' };
        case 'read_nutrition_label':
          await delay(scenario === 'label-slow' ? 2000 : 600);
          if (scenario === 'label-error') {
            throw { kind: 'network', message: 'Sin conexión' };
          }
          return {
            name: 'Producto de etiqueta',
            per_100g: nut(250, 10, 30, 8),
            serving_g: 30,
            unit: 'g',
          };
        case 'save_meal':
          window.__savedMeals = window.__savedMeals || [];
          window.__savedMeals.push({
            date: p.date,
            eaten_at_unix: p.eaten_at_unix,
            photo: p.photo ?? null,
            items: p.items || [],
          });
          return 99;
        case 'delete_meal':
          return null;
        case 'save_photo':
          window.__photoCalls = window.__photoCalls || { save: 0, share: 0 };
          window.__photoCalls.save += 1;
          if (scenario === 'photo-save-error') throw 'No pude guardar la foto en la galería.';
          return null;
        case 'share_photo':
          window.__photoCalls = window.__photoCalls || { save: 0, share: 0 };
          window.__photoCalls.share += 1;
          if (scenario === 'photo-share-error') throw 'No pude compartir la foto.';
          return null;
        case 'save_custom_product': {
          const per = p.per_100g || {};
          return {
            status: 'found',
            product: {
              barcode: p.barcode,
              name: p.name,
              brand: p.brand || null,
              per_100g: {
                kcal: per.kcal || 0,
                protein_g: per.protein_g || 0,
                carbs_g: per.carbs_g || 0,
                fat_g: per.fat_g || 0,
              },
              serving_g: p.serving_g || null,
              package_g: null,
              unit: p.unit || 'g',
              image_data_url: null,
            },
            from_cache: false,
            stale: false,
            source: 'custom',
          };
        }
        case 'delete_custom_product':
          return null;
        case 'stt_models_list':
          return voiceModels.map((m) => ({ ...m }));
        case 'stt_model_download': {
          const model = voiceModels.find((m) => m.id === p.id);
          if (!model) throw 'El modelo de voz elegido no existe.';
          if (model.state === 'installed') return null;
          if (voiceModels.some((m) => m.state === 'downloading' && m.id !== model.id)) {
            throw 'Ya hay una descarga en curso.';
          }
          model.state = 'downloading';
          model.progress = 0;
          for (const pct of [10, 42, 70, 100]) {
            await delay(150);
            model.progress = pct;
            if (window.__emitTauri) {
              window.__emitTauri('stt-model-progress', {
                id: model.id,
                downloaded: Math.round((model.size_bytes * pct) / 100),
                total: model.size_bytes,
                pct,
              });
            }
          }
          model.state = 'installed';
          model.progress = null;
          return null;
        }
        case 'stt_model_cancel_download': {
          const model = voiceModels.find((m) => m.id === p.id);
          if (model && model.state === 'downloading') {
            model.state = 'not_installed';
            model.progress = null;
          }
          return null;
        }
        case 'stt_model_delete': {
          const index = voiceModels.findIndex((m) => m.id === p.id);
          if (index >= 0) voiceModels.splice(index, 1);
          return null;
        }
        case 'stt_model_select': {
          for (const model of voiceModels) model.selected = model.id === p.id;
          return null;
        }
        case 'stt_model_test': {
          window.__sttTestCalls = (window.__sttTestCalls || 0) + 1;
          await delay(200);
          if (scenario === 'voz-error') throw 'No se escuchó nada.';
          return {
            text: 'Me comí dos huevos revueltos con una arepa y un café con leche.',
            load_ms: 1800,
            decode_ms: 2300,
            audio_ms: 4100,
          };
        }
        case 'transcribe_audio': {
          window.__dictationCalls.transcribe += 1;
          window.__dictationCalls.lastRate = p.sample_rate;
          window.__dictationCalls.lastPcmLen = (p.pcm_base64 || '').length;
          if (scenario === 'dictation-platform') {
            throw 'El dictado local solo está disponible en Android.';
          }
          if (scenario === 'dictation-silence') {
            await delay(150);
            throw 'No se escuchó nada.';
          }
          if (scenario === 'dictation-too-short') {
            await delay(150);
            throw 'El audio es demasiado corto: dicta al menos 0,3 segundos.';
          }
          if (scenario === 'dictation-slow') {
            await delay(3200);
          } else {
            await delay(400);
          }
          if (scenario === 'dictation-punct') {
            return { text: '...', duration_ms: 500 };
          }
          if (scenario === 'dictation-empty') {
            return { text: '', duration_ms: 500 };
          }
          return { text: 'Arroz con pollo', duration_ms: 2200 };
        }
        case 'cancel_transcription':
          window.__dictationCalls.cancel += 1;
          return null;
        case 'download_update':
          if (scenario === 'update-slow') await delay(2000);
          return '/tmp/soma.apk';
        case 'install_update':
          return { needs_permission: false };
        case 'open_update_url':
          return null;
        case 'open_ai_studio':
          window.__tutorialCalls.push({ cmd: 'open_ai_studio' });
          if (scenario === 'tutorial-open-error') throw 'No pude abrir el navegador.';
          return null;
        case 'tutorial_status':
          return tutorialStatusFor();
        case 'tutorial_begin':
          window.__tutorialCalls.push({ cmd: 'tutorial_begin' });
          return { has_ai_ready: scenario === 'tutorial-from-settings' };
        case 'tutorial_set_state':
          window.__tutorialCalls.push({ cmd: 'tutorial_set_state', step: p.step });
          return null;
        case 'tutorial_check_key':
          window.__tutorialCalls.push({ cmd: 'tutorial_check_key', key: p.key });
          if (scenario === 'tutorial-key-rejected') {
            throw 'Google no aceptó la clave. Si la acabas de crear, espera un minuto y vuelve a intentar.';
          }
          if (scenario === 'tutorial-key-network') {
            throw 'No hay conexión. Revisa tu internet y vuelve a intentar.';
          }
          if (scenario === 'tutorial-key-other') {
            throw 'No pude comprobar la clave. Vuelve a intentar.';
          }
          if (scenario === 'tutorial-key-slow-leave') {
            await delay(700);
            return null;
          }
          if (scenario === 'tutorial') {
            await delay(250);
            return null;
          }
          return null;
        case 'tutorial_save_key':
          window.__tutorialCalls.push({ cmd: 'tutorial_save_key', key: p.key });
          return { saved: true };
        case 'open_privacy_policy':
          window.__cloudCalls.push({ cmd: 'open_privacy_policy' });
          if (scenario === 'cloud-policy-error') throw 'No pude abrir el navegador.';
          return null;
        case 'load_backup_summary':
          return {
            meals: 214,
            measurements: 12,
            routines: 2,
            custom_products: 3,
            exercise_logs: 5,
            goals: 4,
            photos: 38,
            photo_bytes: 24_000_000,
            first_date: '2026-11-18',
            last_date: '2026-12-21',
            latest_safety: latestSafety,
          };
        case 'export_backup':
        case 'share_backup':
          await delay(120);
          return { cancelled: false, skipped_photos: 2, skipped_rows: 0 };
        case 'pick_backup_file':
          await delay(60);
          return { cancelled: false, path: '/tmp/soma-docs/import-1.soma' };
        case 'preview_backup_file':
          await delay(80);
          return {
            encrypted: !!p.password,
            app_version: '0.4.10',
            date: '2026-12-21',
            schema_version: 1,
            counts: {
              meals: 61,
              measurements: 4,
              routines: 1,
              custom_products: 0,
              exercise_logs: 2,
              goals: 1,
              photos: 12,
            },
            first_date: '2026-11-18',
            last_date: '2026-12-21',
          };
        case 'import_backup_file':
          await delay(120);
          if (p.mode === 'replace') {
            latestSafety = 'soma-seguridad-1700000001.soma';
            return {
              replaced: true,
              added_meals: 214,
              skipped_meals: 0,
              added_measurements: 12,
              added_goals: 4,
              added_custom_products: 3,
              added_exercise_logs: 5,
              photos_written: 38,
              safety_name: latestSafety,
            };
          }
          return {
            replaced: false,
            added_meals: 61,
            skipped_meals: 153,
            added_measurements: 4,
            added_goals: 1,
            added_custom_products: 0,
            added_exercise_logs: 2,
            photos_written: 12,
            safety_name: null,
          };
        case 'restore_safety_backup':
          await delay(80);
          latestSafety = 'soma-seguridad-1700000002.soma';
          return {
            replaced: true,
            added_meals: 214,
            skipped_meals: 0,
            added_measurements: 12,
            added_goals: 4,
            added_custom_products: 3,
            added_exercise_logs: 5,
            photos_written: 38,
            safety_name: latestSafety,
          };
        case 'cleanup_backup_file':
          return null;
        case 'cloud_status':
          return { ...cloudData };
        case 'cloud_sign_in': {
          window.__cloudCalls.push({ cmd: 'cloud_sign_in', adult: p.adult, health: p.health, phrase_loss: p.phrase_loss });
          if (scenario === 'cloud-slow') await delay(1200);
          if (scenario === 'cloud-signin-error') throw 'No hay conexión con Google.';
          if (scenario === 'cloud-cancel') return { outcome: 'cancelled' };
          if (scenario === 'cloud-existing' || scenario === 'cloud-enter-error' || scenario === 'cloud-enter-late' || scenario === 'cloud-lost-phrase') return { outcome: 'existing' };
          if (scenario === 'cloud-signedout') {
            cloudData = cloudLinked('correo@ejemplo.com');
            return { outcome: 'linked' };
          }
          if (scenario === 'cloud-signedin') {
            cloudData = cloudLinked('correo@ejemplo.com');
            return { outcome: 'linked' };
          }
          return { outcome: 'new', words: cloudPhraseWords.slice(), check: [4, 11, 19] };
        }
        case 'cloud_create': {
          window.__cloudCalls.push({ cmd: 'cloud_create', answers: p.answers });
          if (scenario === 'cloud-create-error') throw 'No se pudo activar la sincronización. Inténtalo de nuevo.';
          cloudData = cloudLinked('correo@ejemplo.com', { last_sync_ms: null });
          return { ...cloudData };
        }
        case 'cloud_enter': {
          window.__cloudCalls.push({ cmd: 'cloud_enter', phrase: p.phrase });
          if (scenario === 'cloud-enter-error') throw 'La frase no coincide. Revisa las 24 palabras.';
          if (scenario === 'cloud-enter-late') await delay(1000);
          cloudData = cloudLinked('correo@ejemplo.com', { last_sync_ms: null });
          return { ...cloudData };
        }
        case 'cloud_sync_now':
          window.__cloudCalls.push({ cmd: 'cloud_sync_now' });
          if (scenario === 'cloud-sync-slow') await delay(1000);
          if (scenario === 'cloud-sync-error') throw 'Sin conexión';
          cloudData = { ...cloudData, syncing: false, last_sync_ms: Date.now(), error: null };
          return { ...cloudData };
        case 'cloud_sign_out':
          window.__cloudCalls.push({ cmd: 'cloud_sign_out' });
          if (scenario === 'cloud-signout-error') throw 'No se pudo cerrar la sesión. Revisa tu conexión.';
          cloudData = { available: true, state: 'off', email: null, syncing: false, last_sync_ms: null, error: null, skipped: 0 };
          return { ...cloudData };
        case 'cloud_delete_account':
          window.__cloudCalls.push({ cmd: 'cloud_delete_account' });
          if (scenario === 'cloud-delete-error') throw 'No se pudo borrar la cuenta. Revisa tu conexión.';
          cloudData = { available: true, state: 'off', email: null, syncing: false, last_sync_ms: null, error: null, skipped: 0 };
          return { ...cloudData };
        case 'cloud_cancel_setup':
          window.__cloudCalls.push({ cmd: 'cloud_cancel_setup' });
          return null;
        case 'free_ai_status':
          return { available: freeAiAvailable, active: freeAiAvailable && freeAiActive };
        case 'free_ai_activate':
          window.__freeAiCalls.push({ cmd: 'free_ai_activate', adult: p.adult, health: p.health });
          if (scenario === 'free-ai-activate-error') throw 'No pude activar la IA gratis. Inténtalo de nuevo.';
          if (scenario === 'free-ai-slow') await delay(900);
          freeAiActive = true;
          return { available: true, active: true };
        case 'free_ai_deactivate':
          window.__freeAiCalls.push({ cmd: 'free_ai_deactivate' });
          if (scenario === 'free-ai-deactivate-error') throw 'No pude desactivar la IA gratis. Revisa tu conexión.';
          freeAiActive = false;
          return { available: true, active: false };
        default:
          return null;
      }
    }

    try {
      Object.defineProperty(navigator, 'mediaDevices', {
        configurable: true,
        value: {
          getUserMedia: (constraints) => {
            if (
              (scenario.startsWith('dictation-') || scenario.startsWith('voz-prueba')) &&
              scenario !== 'dictation-denied' &&
              scenario !== 'voz-denied' &&
              realGetUserMedia &&
              constraints &&
              constraints.audio
            ) {
              return realGetUserMedia(constraints);
            }
            return Promise.reject({ name: 'NotAllowedError', message: 'Permiso denegado' });
          },
        },
      });
    } catch (_) {}

    const tauriListeners = {};
    window.__emitTauri = (name, payload) => {
      for (const cb of Array.from(tauriListeners[name] || [])) {
        try {
          cb({ event: name, id: 1, payload });
        } catch (_) {}
      }
    };
    window.__TAURI__ = {
      core: { invoke },
      event: {
        listen: (name, cb) => {
          if (!tauriListeners[name]) tauriListeners[name] = new Set();
          tauriListeners[name].add(cb);
          return Promise.resolve(() => tauriListeners[name].delete(cb));
        },
      },
    };
  })();
}

class CDP {
  constructor(url) {
    this.ws = new WebSocket(url);
    this.nextId = 1;
    this.pending = new Map();
    this.ws.addEventListener('message', (ev) => {
      const msg = JSON.parse(ev.data);
      if (msg.id && this.pending.has(msg.id)) {
        const { resolve, reject } = this.pending.get(msg.id);
        this.pending.delete(msg.id);
        if (msg.error) reject(new Error(msg.error.message || JSON.stringify(msg.error)));
        else resolve(msg.result);
      }
    });
  }
  open() {
    return new Promise((resolve, reject) => {
      this.ws.addEventListener('open', resolve, { once: true });
      this.ws.addEventListener('error', reject, { once: true });
    });
  }
  send(method, params = {}) {
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }
  close() {
    this.ws.close();
  }
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

function checkBrowser() {
  const issues = [];
  const norm = (s) => (s || '').replace(/\s+/g, ' ').trim();
  const main = document.querySelector('main');
  if (!main) return { issues: ['no hay <main>'], title: document.title, h1: '' };

  const accName = (el) => {
    const aria = norm(el.getAttribute('aria-label'));
    if (aria) return aria;
    const labelledby = el.getAttribute('aria-labelledby');
    if (labelledby) {
      const text = norm(
        labelledby
          .split(/\s+/)
          .map((id) => document.getElementById(id)?.textContent || '')
          .join(' '),
      );
      if (text) return text;
    }
    if (el.labels && el.labels.length) {
      const text = norm(Array.from(el.labels).map((l) => l.textContent || '').join(' '));
      if (text) return text;
    }
    if (el.tagName === 'BUTTON' || el.tagName === 'A') {
      const text = norm(el.innerText || el.textContent);
      if (text) return text;
    }
    if (el.tagName === 'IMG') {
      const alt = norm(el.getAttribute('alt'));
      if (alt) return alt;
    }
    const title = norm(el.getAttribute('title'));
    if (title) return title;
    return '';
  };

  const interactive = main.querySelectorAll(
    'button,a[href],input:not([type="hidden"]),select,textarea,[role="tab"],[role="radio"],[role="checkbox"]',
  );
  for (const el of interactive) {
    if (el.closest('[aria-hidden="true"]')) continue;
    const name = accName(el);
    if (!name) {
      issues.push(`elemento interactivo sin nombre: <${el.tagName.toLowerCase()}> ${el.outerHTML.slice(0, 120)}`);
    }
  }

  const fields = main.querySelectorAll(
    'input:not([type="hidden"]),select,textarea',
  );
  for (const el of fields) {
    if (el.closest('[aria-hidden="true"]')) continue;
    const hasLabel =
      (el.labels && el.labels.length > 0) ||
      norm(el.getAttribute('aria-label')) ||
      norm(
        (el.getAttribute('aria-labelledby') || '')
          .split(/\s+/)
          .map((id) => document.getElementById(id)?.textContent || '')
          .join(' '),
      );
    if (!hasLabel) {
      issues.push(`campo sin etiqueta: <${el.tagName.toLowerCase()} id="${el.id}">`);
    }
  }

  const h1s = main.querySelectorAll('h1');
  if (h1s.length !== 1) {
    issues.push(`h1 en main = ${h1s.length} (debe ser 1)`);
  }
  for (const h of h1s) {
    if (h.getAttribute('tabindex') !== '-1') {
      issues.push('el h1 no tiene tabindex="-1"');
    }
  }

  for (const svg of document.querySelectorAll('svg')) {
    if (svg.closest('[aria-hidden="true"]')) continue;
    if (svg.getAttribute('aria-hidden') !== 'true') {
      issues.push(`svg sin aria-hidden="true": ${svg.outerHTML.slice(0, 90)}`);
    }
    if (svg.getAttribute('focusable') !== 'false') {
      issues.push(`svg sin focusable="false": ${svg.outerHTML.slice(0, 90)}`);
    }
  }

  const tabs = document.querySelectorAll('[role="tab"]');
  for (const tab of tabs) {
    const selected = tab.getAttribute('aria-selected');
    if (selected !== 'true' && selected !== 'false') {
      issues.push('pestaña sin aria-selected válido');
    }
  }
  if (tabs.length && !document.querySelector('[role="tablist"]')) {
    issues.push('pestañas sin role="tablist"');
  }
  if (tabs.length && !document.querySelector('[role="tabpanel"]')) {
    issues.push('pestañas sin role="tabpanel"');
  }
  for (const radio of document.querySelectorAll('[role="radio"]')) {
    const checked = radio.getAttribute('aria-checked');
    if (checked !== 'true' && checked !== 'false') {
      issues.push('radio sin aria-checked válido');
    }
  }

  const seen = new Map();
  for (const el of document.querySelectorAll('[id]')) {
    const id = el.id;
    if (seen.has(id)) issues.push(`id duplicado: ${id}`);
    else seen.set(id, el);
  }

  if (!document.querySelector('[aria-live]')) {
    issues.push('no hay región aria-live');
  }
  const live = document.querySelector('#live-region');
  if (!live || !live.getAttribute('aria-live')) {
    issues.push('falta #live-region con aria-live');
  }

  for (const img of document.querySelectorAll('img')) {
    if (!img.hasAttribute('alt')) issues.push(`img sin alt: ${img.outerHTML.slice(0, 80)}`);
  }

  for (const ctrl of main.querySelectorAll('[aria-describedby]')) {
    for (const id of ctrl.getAttribute('aria-describedby').split(/\s+/).filter(Boolean)) {
      if (!document.getElementById(id)) {
        // Referencias a errores condicionales son aceptables si el campo es válido.
        if (ctrl.getAttribute('aria-invalid') === 'true') {
          issues.push(`aria-describedby apunta a id inexistente: ${id}`);
        }
      }
    }
  }

  const active = document.activeElement;
  const dialog = document.querySelector('[role="alertdialog"], .dialog');
  const viewer = main.hasAttribute('data-viewer');
  if (dialog) {
    if (dialog.getAttribute('role') !== 'alertdialog') {
      issues.push('el diálogo no tiene role="alertdialog"');
    }
    if (dialog.getAttribute('aria-modal') !== 'true') {
      issues.push('el diálogo no tiene aria-modal="true"');
    }
    const labelledby = (dialog.getAttribute('aria-labelledby') || '').split(/\s+/).filter(Boolean);
    if (!labelledby.length || labelledby.some((id) => !document.getElementById(id))) {
      issues.push('el diálogo no tiene aria-labelledby válido');
    }
    const describedby = (dialog.getAttribute('aria-describedby') || '').split(/\s+/).filter(Boolean);
    if (!describedby.length || describedby.some((id) => !document.getElementById(id))) {
      issues.push('el diálogo no tiene aria-describedby válido');
    }
    const dialogButtons = Array.from(dialog.querySelectorAll('button,a[href]'));
    const isChoiceDialog = dialog.getAttribute('data-dialog-kind') === 'choice';
    if (dialogButtons.length < 2) {
      issues.push('el diálogo necesita dos botones');
    } else if (!isChoiceDialog) {
      if (!dialogButtons[0].classList.contains('btn-primary')) {
        issues.push('la opción segura del diálogo debe ir primero y ser principal');
      }
      if (!dialogButtons[1].classList.contains('btn-danger-outline')) {
        issues.push('la opción destructiva del diálogo debe ir después con btn-danger-outline');
      }
    }
    if (!active || !dialog.contains(active)) {
      issues.push(`el foco no entra al diálogo: ${active ? active.tagName + '.' + active.className : 'null'}`);
    }
    const siblings = Array.from(dialog.parentElement?.children || []).filter(
      (child) =>
        child !== dialog &&
        !child.classList.contains('dialog-backdrop') &&
        child.id !== 'live-region',
    );
    for (const child of siblings) {
      if (child.getAttribute('aria-hidden') !== 'true' && !child.hasAttribute('inert')) {
        issues.push(`fondo del diálogo no es inerte: <${child.tagName.toLowerCase()} class="${child.className}">`);
        break;
      }
    }
  } else if (viewer) {
    if (!active || !main.contains(active)) {
      issues.push(`foco del visor fuera de main: ${active ? active.tagName + '.' + active.className : 'null'}`);
    }
  } else if (!active || active.tagName !== 'H1') {
    issues.push(`foco no está en h1: ${active ? active.tagName + '.' + active.className : 'null'}`);
  } else if (!main.contains(active)) {
    issues.push('h1 enfocado fuera de main');
  }

  const doc = document.documentElement;
  if (doc.scrollWidth > window.innerWidth + 1) {
    issues.push(`desborde horizontal: scrollWidth=${doc.scrollWidth} innerWidth=${window.innerWidth}`);
  }
  const dock = main.querySelector(':scope > .dock');
  if (dock) {
    window.scrollTo(0, doc.scrollHeight);
    const dockRect = dock.getBoundingClientRect();
    let maxBottom = -Infinity;
    for (const child of main.children) {
      if (child === dock) continue;
      if (child.matches('[role="alertdialog"], .dialog, .dialog-backdrop')) continue;
      const r = child.getBoundingClientRect();
      if (r.width > 0 && r.height > 0 && r.bottom > maxBottom) maxBottom = r.bottom;
    }
    if (maxBottom > dockRect.top + 1) {
      issues.push(
        `contenido final tapado por la barra fija: bottom=${Math.round(maxBottom)} dockTop=${Math.round(dockRect.top)}`,
      );
    }
    window.scrollTo(0, 0);
  }

  return {
    issues,
    title: document.title,
    h1: norm(h1s[0]?.textContent),
    active: active ? active.tagName : '',
  };
}

const CHECK_FN = `(${checkBrowser.toString()})()`;

async function main() {
  const { server, port } = await startServer();
  const userDataDir = mkdtempSync(path.join(tmpdir(), 'soma-a11y-'));
  const chrome = spawn(
    process.env.CHROME_BIN || 'chromium',
    [
      '--headless=new',
      '--no-sandbox',
      '--disable-gpu',
      '--disable-dev-shm-usage',
      '--hide-scrollbars',
      '--remote-debugging-port=0',
      '--user-data-dir=' + userDataDir,
      '--window-size=360,800',
      '--autoplay-policy=no-user-gesture-required',
      '--use-fake-device-for-media-stream',
      '--use-fake-ui-for-media-stream',
      'about:blank',
    ],
    { stdio: ['ignore', 'ignore', 'pipe'] },
  );
  let stderr = '';
  chrome.stderr.on('data', (chunk) => {
    stderr += chunk.toString();
  });

  let wsBrowser = '';
  for (let i = 0; i < 200; i++) {
    const m = stderr.match(/DevTools listening on (ws:\/\/[^\s]+)/);
    if (m) {
      wsBrowser = m[1];
      break;
    }
    await sleep(50);
  }
  if (!wsBrowser) {
    console.error('No pude iniciar Chromium headless.\n' + stderr);
    chrome.kill();
    server.close();
    process.exit(2);
  }
  const debugPort = new URL(wsBrowser).port;
  let target = null;
  for (let i = 0; i < 100 && !target; i++) {
    try {
      const list = await (await fetch(`http://127.0.0.1:${debugPort}/json/list`)).json();
      target = list.find((t) => t.type === 'page');
    } catch (_) {}
    if (!target) await sleep(50);
  }
  if (!target) {
    console.error('No pude obtener la pestaña de Chromium.');
    chrome.kill();
    server.close();
    process.exit(2);
  }

  const cdp = new CDP(target.webSocketDebuggerUrl);
  await cdp.open();
  await cdp.send('Page.enable');
  await cdp.send('Runtime.enable');
  await cdp.send('Emulation.setDeviceMetricsOverride', {
    width: 360,
    height: 800,
    deviceScaleFactor: 1,
    mobile: true,
  });
  await cdp.send('Page.addScriptToEvaluateOnNewDocument', {
    source: `(${mockScript.toString()})();`,
  });

  const evaluate = async (expression) => {
    const res = await cdp.send('Runtime.evaluate', {
      expression,
      awaitPromise: true,
      returnByValue: true,
      userGesture: true,
    });
    if (res.exceptionDetails) {
      throw new Error(
        res.exceptionDetails.exception?.description ||
          res.exceptionDetails.text ||
          JSON.stringify(res.exceptionDetails),
      );
    }
    return res.result ? res.result.value : undefined;
  };

  const waitFor = async (expression, timeout = 6000) => {
    const started = Date.now();
    while (Date.now() - started < timeout) {
      try {
        if (await evaluate(expression)) return true;
      } catch (_) {}
      await sleep(50);
    }
    return false;
  };

  const failures = [];
  const visited = [];

  const load = async (scenario, weekday = null) => {
    const url =
      `http://127.0.0.1:${port}/index.html?scenario=${encodeURIComponent(scenario)}` +
      (weekday === null ? '' : `&weekday=${weekday}`);
    await cdp.send('Page.navigate', { url });
    const ok = await waitFor(
      `document.readyState === 'complete' && !!document.querySelector('main h1') && !document.querySelector('main h1').textContent.includes('Cargando')`,
      8000,
    );
    if (!ok) throw new Error(`La app no cargó en escenario ${scenario}`);
    if (rootFont) {
      await evaluate(
        `(() => { document.documentElement.style.fontSize = ${JSON.stringify(rootFont)}; return true; })()`,
      );
      await sleep(80);
    }
    await sleep(120);
  };

  const waitH1 = async (text, timeout = 6000) => {
    const ok = await waitFor(
      `(() => { const h = document.querySelector('main h1'); return !!h && h.textContent.includes(${JSON.stringify(text)}); })()`,
      timeout,
    );
    if (!ok) {
      const got = await evaluate(
        `document.querySelector('main h1')?.textContent || '(sin h1)'`,
      );
      throw new Error(`Esperaba h1 que contenga ${JSON.stringify(text)} y encontré ${JSON.stringify(got)}`);
    }
    await waitFor(`document.activeElement && document.activeElement.tagName === 'H1'`, 2500);
    await sleep(80);
  };

  const waitDocTitle = async (text, timeout = 6000) => {
    const ok = await waitFor(
      `document.title.includes(${JSON.stringify(text)}) && !!document.querySelector('main h1')`,
      timeout,
    );
    if (!ok) throw new Error(`Esperaba document.title con ${JSON.stringify(text)}`);
    await waitFor(`document.activeElement && document.activeElement.tagName === 'H1'`, 2500);
    await sleep(80);
  };

  const clickText = async (text) => {
    const ok = await evaluate(
      `(() => {
        const norm = (s) => (s || '').replace(/\\s+/g, ' ').trim();
        const els = Array.from(document.querySelectorAll('button, a[href]'));
        const el = els.find((e) => !e.closest('[aria-hidden="true"]') && (norm(e.getAttribute('aria-label')) === ${JSON.stringify(text)} || norm(e.innerText) === ${JSON.stringify(text)} || norm(e.textContent) === ${JSON.stringify(text)}));
        if (!el) return false;
        el.click();
        return true;
      })()`,
    );
    if (!ok) throw new Error(`No encontré botón/enlace con texto ${JSON.stringify(text)}`);
  };

  const clickSelector = async (selector) => {
    const ok = await evaluate(
      `(() => { const el = document.querySelector(${JSON.stringify(selector)}); if (!el) return false; el.click(); return true; })()`,
    );
    if (!ok) throw new Error(`No encontré selector ${selector}`);
  };

  const fill = async (selector, value) => {
    const ok = await evaluate(
      `(() => {
        const el = document.querySelector(${JSON.stringify(selector)});
        if (!el) return false;
        const proto = el.tagName === 'TEXTAREA' ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
        const setter = Object.getOwnPropertyDescriptor(proto, 'value').set;
        setter.call(el, ${JSON.stringify(value)});
        el.dispatchEvent(new Event('input', { bubbles: true }));
        el.dispatchEvent(new Event('change', { bubbles: true }));
        return true;
      })()`,
    );
    if (!ok) throw new Error(`No encontré campo ${selector}`);
    await sleep(50);
  };

  const setFile = async (selector) => {
    const b64 =
      'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAusB9Wl2nWQAAAAASUVORK5CYII=';
    const ok = await evaluate(
      `(() => {
        const el = document.querySelector(${JSON.stringify(selector)});
        if (!el) return false;
        const bytes = Uint8Array.from(atob(${JSON.stringify(b64)}), (c) => c.charCodeAt(0));
        const file = new File([bytes], 'etiqueta.png', { type: 'image/png' });
        const dt = new DataTransfer();
        dt.items.add(file);
        el.files = dt.files;
        el.dispatchEvent(new Event('change', { bubbles: true }));
        return true;
      })()`,
    );
    if (!ok) throw new Error(`No encontré input de archivo ${selector}`);
  };

  const setFiles = async (selector, count) => {
    const b64 =
      'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAusB9Wl2nWQAAAAASUVORK5CYII=';
    const ok = await evaluate(
      `(() => {
        const el = document.querySelector(${JSON.stringify(selector)});
        if (!el) return false;
        const bytes = Uint8Array.from(atob(${JSON.stringify(b64)}), (c) => c.charCodeAt(0));
        const dt = new DataTransfer();
        for (let i = 0; i < ${count}; i++) {
          dt.items.add(new File([bytes], 'maquina-' + i + '.png', { type: 'image/png' }));
        }
        el.files = dt.files;
        el.dispatchEvent(new Event('change', { bubbles: true }));
        return true;
      })()`,
    );
    if (!ok) throw new Error(`No encontré input de archivo ${selector}`);
  };

  const screenshots = [];
  const check = async (name) => {
    const res = await evaluate(CHECK_FN);
    const issues = res.issues || [];
    visited.push(name);
    if (issues.length === 0) {
      console.log(`OK   ${name}  [${res.title}]  h1="${res.h1.slice(0, 60)}"`);
    } else {
      console.log(`FAIL ${name}  [${res.title}]  h1="${res.h1.slice(0, 60)}"`);
      for (const issue of issues) console.log(`     - ${issue}`);
      failures.push({ name, issues });
    }
    if (shotsDir && (!shotOnly || shotOnly.has(name))) {
      await evaluate(`window.scrollTo(0, 0); true`);
      const shot = await cdp.send('Page.captureScreenshot', { format: 'png' });
      const file = path.join(shotsDir, name.replace(/[^a-zA-Z0-9_-]+/g, '_') + '.png');
      writeFileSync(file, Buffer.from(shot.data, 'base64'));
      screenshots.push(file);
    }
  };

  const openTodayBarcode = async () => {
    await clickSelector('button[aria-label="Escanear código de barras"]');
    await waitH1('Escanear código');
  };
  const goManualCodeAndSearch = async (code) => {
    await clickText('Número');
    await waitH1('Número del código');
    await fill('#bc', code);
    await clickText('Buscar producto');
  };
  const openSettings = async () => {
    await clickSelector('button[aria-label="Ajustes"]');
    await waitH1('Ajustes');
  };
  const goBackHoy = async () => {
    await clickText('Volver a Hoy');
    await waitH1('Hoy');
  };
  const expectDialog = async (name, title, safeLabel, dangerLabel) => {
    await waitFor(`!!document.querySelector('[role="alertdialog"]')`, 2500);
    await waitFor(
      `document.activeElement && document.activeElement.closest('[role="alertdialog"]') !== null`,
      2000,
    );
    const copy = await evaluate(
      `(() => {
        const d = document.querySelector('[role="alertdialog"]');
        if (!d) return null;
        return {
          text: d.textContent.replace(/\\s+/g, ' ').trim(),
          buttons: Array.from(d.querySelectorAll('button,a[href]')).map((b) => b.textContent.trim()),
        };
      })()`,
    );
    if (
      !copy ||
      !copy.text.includes(title) ||
      !copy.buttons ||
      copy.buttons[0] !== safeLabel ||
      copy.buttons[1] !== dangerLabel
    ) {
      throw new Error(`${name}: diálogo inesperado ${JSON.stringify(copy)}`);
    }
    await sleep(60);
    await check(name);
    return copy;
  };
  const browserBack = async () => {
    await evaluate('history.back(); true');
    await sleep(180);
  };

  try {
    // ---------- Hoy, Detalle, Ajustes, Mi plan, Progreso, Rutina ----------
    await load('default');
    await waitH1('Hoy');
    await check('Hoy');
    const rowLabel = await evaluate(
      `document.querySelector('.line')?.getAttribute('aria-label') || ''`,
    );
    if (!/resta \d+ kilocalor/i.test(rowLabel) || !/(quedan|quedaban) [\d.]+ kilocalor/i.test(rowLabel)) {
      failures.push({ name: 'Hoy fila hablada', issues: [`aria-label inesperado: ${rowLabel}`] });
      console.log(`FAIL Hoy fila hablada\n     - aria-label inesperado: ${rowLabel}`);
    } else {
      console.log(`OK   Hoy fila hablada  "${rowLabel}"`);
    }

    await clickSelector('.line');
    await waitDocTitle('Detalle de la comida');
    await check('Detalle');

    await clickText('Volver');
    await waitH1('Hoy');

    await openSettings();
    await check('Ajustes');
    const adaptiveOn = await evaluate(
      `document.querySelector('button[role="switch"][aria-labelledby="adaptive-sw-l"]')?.getAttribute('aria-checked')`,
    );
    if (adaptiveOn !== 'true') {
      failures.push({ name: 'Ajuste adaptativo por defecto', issues: [`aria-checked=${adaptiveOn}`] });
      console.log(`FAIL Ajuste adaptativo por defecto\n     - aria-checked=${adaptiveOn}`);
    } else {
      console.log('OK   Ajuste adaptativo por defecto  activado');
    }
    const webResearchOn = await evaluate(
      `document.querySelector('button[role="switch"][aria-labelledby="web-research-sw-l"]')?.getAttribute('aria-checked')`,
    );
    if (webResearchOn !== 'true') {
      failures.push({ name: 'Investigar en la web por defecto', issues: [`aria-checked=${webResearchOn}`] });
      console.log(`FAIL Investigar en la web por defecto\n     - aria-checked=${webResearchOn}`);
    } else {
      console.log('OK   Investigar en la web por defecto  activado');
    }
    await clickSelector('button[role="switch"][aria-labelledby="web-research-sw-l"]');
    await sleep(80);
    const webResearchToggled = await evaluate(
      `document.querySelector('button[role="switch"][aria-labelledby="web-research-sw-l"]')?.getAttribute('aria-checked')`,
    );
    if (webResearchToggled !== 'false') {
      failures.push({ name: 'Interruptor Investigar en la web', issues: [`aria-checked=${webResearchToggled}`] });
      console.log(`FAIL Interruptor Investigar en la web\n     - aria-checked=${webResearchToggled}`);
    } else {
      console.log('OK   Interruptor Investigar en la web  cambia a desactivado');
    }
    await clickSelector('button[role="switch"][aria-labelledby="web-research-sw-l"]');
    await sleep(80);

    // S31: selects de proveedor y modelo, clave guardada sin valor claro, nota de búsqueda web.
    const aiSettings = await evaluate(
      `(() => {
        const provider = document.querySelector('#provider');
        const model = document.querySelector('#model');
        const key = document.querySelector('#key');
        const keyLabel = document.querySelector('label[for="key"]');
        const providerLabel = document.querySelector('label[for="provider"]');
        const modelLabel = document.querySelector('label[for="model"]');
        const saved = document.querySelector('#key-saved');
        return {
          providerTag: provider?.tagName,
          modelTag: model?.tagName,
          providerValue: provider?.value,
          providerOptions: Array.from(provider?.options || []).map((o) => o.textContent.trim()),
          modelValue: model?.value,
          modelOptions: Array.from(model?.options || []).map((o) => o.value),
          keyValue: key?.value,
          keyPlaceholder: key?.placeholder,
          providerLabel: providerLabel?.textContent.trim(),
          modelLabel: modelLabel?.textContent.trim(),
          keyLabel: keyLabel?.textContent.trim(),
          savedText: saved?.textContent.trim() || '',
          note: !!document.querySelector('#web-research-note'),
          updateButton: Array.from(document.querySelectorAll('main button')).some((b) => b.textContent.trim() === 'Actualizar lista'),
        };
      })()`,
    );
    const aiIssues = [];
    if (aiSettings.providerTag !== 'SELECT' || aiSettings.modelTag !== 'SELECT') aiIssues.push('proveedor/modelo no son select');
    if (aiSettings.providerValue !== 'gemini' || !aiSettings.providerOptions.includes('OpenAI') || !aiSettings.providerOptions.includes('Anthropic')) aiIssues.push(`opciones de proveedor: ${JSON.stringify(aiSettings.providerOptions)}`);
    if (aiSettings.modelValue !== 'gemini-3.5-flash-lite' || !aiSettings.modelOptions.includes('gemini-3.5-flash')) aiIssues.push(`opciones de modelo: ${JSON.stringify(aiSettings.modelOptions)}`);
    if (aiSettings.keyValue !== '' || aiSettings.keyPlaceholder !== 'Clave guardada' || !aiSettings.savedText.includes('Clave guardada')) aiIssues.push(`estado clave guardada: ${JSON.stringify(aiSettings)}`);
    if (aiSettings.providerLabel !== 'Proveedor de IA' || aiSettings.modelLabel !== 'Modelo' || aiSettings.keyLabel !== 'Clave de Gemini') aiIssues.push(`etiquetas: ${JSON.stringify(aiSettings)}`);
    if (aiSettings.note) aiIssues.push('nota de búsqueda web visible con Gemini');
    if (!aiSettings.updateButton) aiIssues.push('falta botón Actualizar lista');
    if (aiIssues.length) {
      failures.push({ name: 'Ajustes proveedor y modelo', issues: aiIssues });
      console.log(`FAIL Ajustes proveedor y modelo\n     - ${aiIssues.join('\n     - ')}`);
    } else {
      console.log('OK   Ajustes proveedor y modelo  selects con etiquetas, clave guardada y botón de lista');
    }

    // Cambiar proveedor con teclado/change: OpenAI muestra nota y sin clave guardada.
    await evaluate(
      `(() => {
        const select = document.querySelector('#provider');
        select.focus();
        select.value = 'openai';
        select.dispatchEvent(new Event('change', { bubbles: true }));
        return true;
      })()`,
    );
    await sleep(100);
    const openaiView = await evaluate(
      `(() => {
        const key = document.querySelector('#key');
        const label = document.querySelector('label[for="key"]')?.textContent.trim();
        const model = document.querySelector('#model');
        const note = document.querySelector('#web-research-note');
        return {
          keyLabel: label,
          placeholder: key?.placeholder || '',
          saved: !!document.querySelector('#key-saved'),
          modelValue: model?.value,
          modelOptions: Array.from(model?.options || []).map((o) => o.value),
          note: note?.textContent.trim() || '',
        };
      })()`,
    );
    const openaiIssues = [];
    if (openaiView.keyLabel !== 'Clave de OpenAI') openaiIssues.push(`label=${openaiView.keyLabel}`);
    if (openaiView.placeholder !== '' || openaiView.saved) openaiIssues.push('mostró clave guardada de OpenAI sin tener clave');
    if (openaiView.modelValue !== 'gpt-6-luna' || !openaiView.modelOptions.includes('gpt-6.1-terra')) openaiIssues.push(`modelo=${JSON.stringify(openaiView)}`);
    if (!openaiView.note.includes('«Estimado»')) openaiIssues.push(`nota búsqueda web: ${openaiView.note}`);
    if (openaiIssues.length) {
      failures.push({ name: 'Ajustes proveedor OpenAI', issues: openaiIssues });
      console.log(`FAIL Ajustes proveedor OpenAI\n     - ${openaiIssues.join('\n     - ')}`);
    } else {
      console.log('OK   Ajustes proveedor OpenAI  nota de «Estimado» y clave independiente');
    }

    // Volver a Gemini conserva la clave guardada de Gemini.
    await evaluate(
      `(() => {
        const select = document.querySelector('#provider');
        select.value = 'gemini';
        select.dispatchEvent(new Event('change', { bubbles: true }));
        return true;
      })()`,
    );
    await sleep(100);
    const geminiAgain = await evaluate(
      `(() => ({ placeholder: document.querySelector('#key')?.placeholder || '', saved: !!document.querySelector('#key-saved'), note: !!document.querySelector('#web-research-note') }))()`,
    );
    if (geminiAgain.placeholder !== 'Clave guardada' || !geminiAgain.saved || geminiAgain.note) {
      failures.push({ name: 'Ajustes volver a Gemini', issues: [JSON.stringify(geminiAgain)] });
      console.log(`FAIL Ajustes volver a Gemini\n     - ${JSON.stringify(geminiAgain)}`);
    } else {
      console.log('OK   Ajustes volver a Gemini  clave guardada intacta');
    }

    // Actualizar lista con el botón: refresca las opciones del select de modelo.
    await clickText('Actualizar lista');
    await sleep(200);
    const refreshedModels = await evaluate(`Array.from(document.querySelector('#model')?.options || []).map((o) => o.value)`);
    if (!refreshedModels.includes('gemini-3.5-flash-lite') || refreshedModels.length < 2) {
      failures.push({ name: 'Ajustes actualizar lista', issues: [JSON.stringify(refreshedModels)] });
      console.log(`FAIL Ajustes actualizar lista\n     - ${JSON.stringify(refreshedModels)}`);
    } else {
      console.log('OK   Ajustes actualizar lista  opciones del modelo actualizadas');
    }

    // Aviso cuando el modelo guardado desaparece de la lista.
    await load('model-fallback');
    await waitH1('Hoy');
    await openSettings();
    const fallbackNotice = await evaluate(`document.querySelector('#model-help')?.textContent || ''`);
    if (!fallbackNotice.includes('ya no está disponible')) {
      failures.push({ name: 'Ajustes aviso modelo desaparecido', issues: [fallbackNotice] });
      console.log(`FAIL Ajustes aviso modelo desaparecido\n     - ${fallbackNotice}`);
    } else {
      console.log('OK   Ajustes aviso modelo desaparecido  vuelve al predeterminado con aviso');
    }
    await clickSelector('button[aria-label="Volver"]');
    await waitH1('Hoy');

    // S31: quitar clave con confirmación S17 (opción segura primero, foco inicial, Escape seguro).
    await load('default');
    await waitH1('Hoy');
    await openSettings();
    await waitH1('Ajustes');
    await clickText('Quitar clave');
    await expectDialog(
      'Ajustes confirmar quitar clave',
      '¿Quitar la clave de Gemini?',
      'Conservar',
      'Quitar',
    );
    await evaluate(
      `(() => { document.querySelector('[role="alertdialog"]').dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true })); return true; })()`,
    );
    await waitFor(`!document.querySelector('[role="alertdialog"]')`, 2000);
    await sleep(80);
    const keyStillSaved = await evaluate(
      `({ saved: !!document.querySelector('#key-saved'), placeholder: document.querySelector('#key')?.placeholder || '', remove: Array.from(document.querySelectorAll('main button')).some((b) => b.textContent.trim() === 'Quitar clave') })`,
    );
    if (!keyStillSaved.saved || keyStillSaved.placeholder !== 'Clave guardada' || !keyStillSaved.remove) {
      failures.push({ name: 'Ajustes conservar clave', issues: [JSON.stringify(keyStillSaved)] });
      console.log(`FAIL Ajustes conservar clave\n     - ${JSON.stringify(keyStillSaved)}`);
    } else {
      console.log('OK   Ajustes conservar clave  Escape conserva la clave guardada');
    }
    await clickText('Quitar clave');
    await expectDialog(
      'Ajustes confirmar quitar clave 2',
      '¿Quitar la clave de Gemini?',
      'Conservar',
      'Quitar',
    );
    await clickText('Quitar');
    await waitFor(`!document.querySelector('#key-saved') && !Array.from(document.querySelectorAll('main button')).some((b) => b.textContent.trim() === 'Quitar clave')`, 2500);
    const afterDeleteKey = await evaluate(
      `({ deleted: window.__deletedAiKeys || [], placeholder: document.querySelector('#key')?.placeholder || '', saved: !!document.querySelector('#key-saved') })`,
    );
    if (!afterDeleteKey.deleted.includes('gemini') || afterDeleteKey.saved || afterDeleteKey.placeholder === 'Clave guardada') {
      failures.push({ name: 'Ajustes quitar clave', issues: [JSON.stringify(afterDeleteKey)] });
      console.log(`FAIL Ajustes quitar clave\n     - ${JSON.stringify(afterDeleteKey)}`);
    } else {
      console.log('OK   Ajustes quitar clave  botón desaparece y clave de Gemini eliminada');
    }

    await load('default');
    await waitH1('Hoy');
    await openSettings();
    await waitH1('Ajustes');
    await clickText('Editar mi plan');
    await waitH1('Mi plan');
    await check('Mi plan');
    const observedText = await evaluate(`document.querySelector('main')?.textContent || ''`);
    if (!observedText.includes('Gasto observado') || !observedText.includes('Basado en tus últimos 28 días')) {
      failures.push({ name: 'Mi plan gasto observado', issues: ['falta «Gasto observado» o «Basado en tus últimos 28 días»'] });
      console.log('FAIL Mi plan gasto observado\n     - falta la línea o el texto de base');
    } else {
      console.log('OK   Mi plan gasto observado  Gasto observado + Basado en tus últimos 28 días');
    }
    await clickText('Volver a Ajustes');
    await waitH1('Ajustes');
    await clickText('Ver progreso');
    await waitH1('Progreso');
    await check('Progreso');
    await clickText('Volver a Ajustes');
    await waitH1('Ajustes');
    await clickText('Volver');
    await waitH1('Hoy');

    // ---------- T70: perfil, fecha nativa, medidas opcionales y ritmo ----------
    {
      const issues = [];
      const overflow = async (label) => {
        const m = await evaluate(`(() => ({
          scrollWidth: document.documentElement.scrollWidth,
          innerWidth: window.innerWidth,
          clientWidth: document.documentElement.clientWidth || window.innerWidth,
        }))()`);
        if (m.scrollWidth > m.innerWidth || m.scrollWidth > m.clientWidth) {
          issues.push(`desborde horizontal en ${label} 320px: scrollWidth=${m.scrollWidth} innerWidth=${m.innerWidth}`);
        }
      };
      await cdp.send('Emulation.setDeviceMetricsOverride', { width: 320, height: 800, deviceScaleFactor: 2, mobile: true });
      await load('default');
      await waitH1('Hoy');
      await openSettings();
      await clickText('Editar mi plan');
      await waitH1('Mi plan');
      const plan = await evaluate(`(() => {
        const birth = document.getElementById('birth');
        const details = document.querySelector('details.optional-measures');
        const detailFields = details ? Array.from(details.querySelectorAll('.field label')).map((l) => l.textContent.trim()) : [];
        const paceField = document.getElementById('pace-label')?.closest('.field');
        const labels = Array.from(document.querySelectorAll('main .form label')).map((l) => l.textContent.trim());
        return {
          birthType: birth?.type,
          birthValue: birth?.value,
          birthMin: birth?.min,
          birthMax: birth?.max,
          birthHelp: document.getElementById('birth-help')?.textContent.trim(),
          formatHelp: (document.querySelector('main')?.textContent || '').includes('Formato AAAA-MM-DD.'),
          detailsOpen: details?.open,
          detailsSummary: details?.querySelector('summary')?.textContent.trim(),
          detailsText: details?.querySelector('p.help')?.textContent.trim(),
          detailFields,
          neckHelp: details?.querySelector('#neck')?.closest('.field')?.querySelector('.help')?.textContent.trim(),
          hipHelp: details?.querySelector('#hip')?.closest('.field')?.querySelector('.help')?.textContent.trim(),
          visibleLabels: labels.filter((l) => ['Cintura al ombligo', 'Peso objetivo'].includes(l)),
          paceLabel: document.getElementById('pace-label')?.textContent.trim(),
          paceButtons: Array.from(paceField?.querySelectorAll('.seg button') || []).map((b) => b.textContent.trim()),
          paceHelp: paceField?.querySelector('.help')?.textContent.trim(),
        };
      })()`);
      if (plan.birthType !== 'date' || plan.birthValue !== '1990-05-15') {
        issues.push(`input de nacimiento incorrecto: ${JSON.stringify(plan)}`);
      }
      if (!/^\d{4}-\d{2}-\d{2}$/.test(plan.birthMin || '') || !/^\d{4}-\d{2}-\d{2}$/.test(plan.birthMax || '')) {
        issues.push(`min/max de nacimiento inválidos: ${plan.birthMin} / ${plan.birthMax}`);
      }
      if (plan.birthHelp !== '' || plan.formatHelp) {
        issues.push(`ayuda de formato indebida: ${JSON.stringify(plan.birthHelp)} format=${plan.formatHelp}`);
      }
      if (!plan.detailsOpen || plan.detailsSummary !== 'Medidas opcionales') {
        issues.push(`grupo opcional abierto/etiqueta incorrectos: ${JSON.stringify({ open: plan.detailsOpen, summary: plan.detailsSummary })}`);
      }
      if (plan.detailsText !== 'Sirven para estimar tu porcentaje de grasa. Si no las sabes, déjalas vacías.' ||
          JSON.stringify(plan.detailFields) !== JSON.stringify(['Cuello', 'Cadera'])) {
        issues.push(`contenido de medidas opcionales incorrecto: ${JSON.stringify(plan)}`);
      }
      if (plan.neckHelp !== 'Mide justo debajo de la nuez, sin apretar.' ||
          plan.hipHelp !== 'Mide la parte más ancha de los glúteos. Solo se usa en mujeres.') {
        issues.push(`ayudas de cuello/cadera incorrectas: ${JSON.stringify({ neck: plan.neckHelp, hip: plan.hipHelp })}`);
      }
      if (JSON.stringify(plan.visibleLabels) !== JSON.stringify(['Cintura al ombligo', 'Peso objetivo'])) {
        issues.push(`campos visibles del perfil inesperados: ${JSON.stringify(plan.visibleLabels)}`);
      }
      if (plan.paceLabel !== '¿Qué tan rápido?' ||
          JSON.stringify(plan.paceButtons) !== JSON.stringify(['Suave', 'Recomendado', 'Rápido']) ||
          plan.paceHelp !== 'Bajar cerca de 0,5 kg por semana (unos 2 kg al mes).') {
        issues.push(`control de ritmo incorrecto: ${JSON.stringify(plan)}`);
      }
      await overflow('Mi plan');
      const clipped = await evaluate(`Array.from(document.querySelectorAll('main .seg button'))
        .filter((b) => b.scrollWidth > b.clientWidth).map((b) => b.textContent.trim())`);
      if (clipped.length) issues.push(`opciones cortadas a 320px: ${clipped.join(', ')}`);
      await check('Mi plan perfil y medidas');

      const paceHelp = async () => evaluate(`document.getElementById('pace-label')?.closest('.field')?.querySelector('.help')?.textContent.trim()`);
      await clickText('Suave');
      if (await paceHelp() !== 'Bajar cerca de 0,25 kg por semana (unos 1 kg al mes).') {
        issues.push(`ayuda de ritmo Suave incorrecta: ${await paceHelp()}`);
      }
      await clickText('Ganar músculo');
      if (await paceHelp() !== 'Subir cerca de 0,25 kg por semana (unos 1 kg al mes).') {
        issues.push(`ayuda de ganancia con 0,25 incorrecta: ${await paceHelp()}`);
      }
      await clickText('Rápido');
      if (await paceHelp() !== 'Subir cerca de 0,75 kg por semana (unos 3 kg al mes).') {
        issues.push(`ayuda de ganancia con 0,75 incorrecta: ${await paceHelp()}`);
      }
      await clickText('Mantener');
      if (await paceHelp() !== 'Para mantener tu peso no necesitas elegir un ritmo.') {
        issues.push(`ayuda de mantener incorrecta: ${await paceHelp()}`);
      }
      await clickText('Perder grasa');
      await clickText('Recomendado');

      await fill('#birth', '');
      await clickText('Guardar plan');
      await waitFor(
        `!!Array.from(document.querySelectorAll('[role="alert"]')).find((e) => e.textContent.includes('Escribe tu fecha de nacimiento.'))`,
        2500,
      );
      if (await evaluate(`document.getElementById('birth')?.getAttribute('aria-invalid')`) !== 'true') {
        issues.push('fecha vacía no marcó aria-invalid');
      }
      await fill('#birth', '2099-01-01');
      await clickText('Guardar plan');
      await waitFor(
        `!!Array.from(document.querySelectorAll('[role="alert"]')).find((e) => e.textContent.includes('La fecha de nacimiento no puede estar en el futuro.'))`,
        2500,
      );
      await fill('#birth', '1990-05-15');
      await waitFor(
        `!Array.from(document.querySelectorAll('[role="alert"]')).some((e) => e.textContent.includes('fecha de nacimiento') || e.textContent.includes('La edad debe'))`,
        2000,
      );
      if (issues.length) {
        failures.push({ name: 'Mi plan T70', issues });
        console.log(`FAIL Mi plan T70\n     - ${issues.join('\n     - ')}`);
      } else {
        console.log('OK   Mi plan T70  fecha nativa, medidas opcionales abiertas, ritmo y errores de fecha');
      }
      issues.length = 0;

      await clickText('Volver a Ajustes');
      await waitH1('Ajustes');
      await clickText('Ver progreso');
      await waitH1('Progreso');
      const progressOpen = await evaluate(`(() => {
        const d = document.querySelector('details.optional-measures');
        return {
          open: d?.open,
          labels: Array.from(d?.querySelectorAll('.field label') || []).map((l) => l.textContent.trim()),
          neckHelp: d?.querySelector('#m-neck')?.closest('.field')?.querySelector('.help')?.textContent.trim(),
          hipHelp: d?.querySelector('#m-hip')?.closest('.field')?.querySelector('.help')?.textContent.trim(),
        };
      })()`);
      if (!progressOpen.open || JSON.stringify(progressOpen.labels) !== JSON.stringify(['Cuello', 'Cadera']) ||
          progressOpen.neckHelp !== 'Mide justo debajo de la nuez, sin apretar.' ||
          progressOpen.hipHelp !== 'Mide la parte más ancha de los glúteos. Solo se usa en mujeres.') {
        issues.push(`medidas opcionales en Progreso incorrectas: ${JSON.stringify(progressOpen)}`);
      }
      await overflow('Progreso');
      await check('Progreso medidas opcionales');

      await load('sin-opcionales');
      await waitH1('Hoy');
      await openSettings();
      await clickText('Editar mi plan');
      await waitH1('Mi plan');
      if (await evaluate(`document.querySelector('details.optional-measures')?.open`) !== false) {
        issues.push('medidas opcionales deberían iniciar cerradas sin valores');
      }
      await fill('#neck', '999');
      await clickText('Guardar plan');
      await waitFor(
        `!!Array.from(document.querySelectorAll('[role="alert"]')).find((e) => e.textContent.includes('El cuello debe estar entre 20 y 100 cm.'))`,
        2500,
      );
      const neckState = await evaluate(`(() => {
        const d = document.querySelector('details.optional-measures');
        const neck = document.getElementById('neck');
        return { open: d?.open, invalid: neck?.getAttribute('aria-invalid'), focused: document.activeElement?.id };
      })()`);
      if (!neckState.open || neckState.invalid !== 'true') {
        issues.push(`error de cuello no abrió/marcó el grupo: ${JSON.stringify(neckState)}`);
      }
      await overflow('Mi plan con error');
      // Clearing the field to retype it must keep the group open and the caret in place.
      await evaluate(`document.getElementById('neck').focus()`);
      await fill('#neck', '');
      await sleep(150);
      const cleared = await evaluate(`({
        open: document.querySelector('details.optional-measures')?.open,
        focused: document.activeElement?.id,
      })`);
      if (!cleared.open || cleared.focused !== 'neck') {
        issues.push(`borrar el cuello cerró el grupo o quitó el foco: ${JSON.stringify(cleared)}`);
      }
      // The user can still close it, and a new error opens it again.
      await clickSelector('details.optional-measures summary');
      await waitFor(`document.querySelector('details.optional-measures')?.open === false`, 2000);
      const weight = await evaluate(`document.getElementById('weight').value`);
      await fill('#weight', '71');
      await sleep(150);
      if (await evaluate(`document.querySelector('details.optional-measures')?.open`) !== false) {
        issues.push('editar otro campo reabrió el grupo que el usuario cerró');
      }
      await fill('#weight', weight);
      await fill('#neck', '999');
      await waitFor(`document.querySelector('details.optional-measures')?.open === true`, 2000);
      await clickSelector('details.optional-measures summary');
      await waitFor(`document.querySelector('details.optional-measures')?.open === false`, 2000);
      await clickText('Guardar plan');
      await waitFor(`document.querySelector('details.optional-measures')?.open === true`, 2500);
      await fill('#neck', '');

      await clickText('Volver a Ajustes');
      await waitH1('Ajustes');
      await clickText('Ver progreso');
      await waitH1('Progreso');
      if (await evaluate(`document.querySelector('details.optional-measures')?.open`) !== false) {
        issues.push('medidas opcionales en Progreso deberían iniciar cerradas sin valores');
      }
      await clickSelector('details.optional-measures summary');
      await waitFor(`document.querySelector('details.optional-measures')?.open === true`, 2000);
      await overflow('Progreso grupo abierto');
      await check('Progreso medidas opcionales cerrado');

      await cdp.send('Emulation.setDeviceMetricsOverride', { width: 360, height: 800, deviceScaleFactor: 2, mobile: true });
      if (issues.length) {
        failures.push({ name: 'T70 perfil y medidas', issues });
        console.log(`FAIL T70 perfil y medidas\n     - ${issues.join('\n     - ')}`);
      } else {
        console.log('OK   T70 perfil y medidas  grupo cerrado sin valores, abre al escribir y sin desborde a 320px');
      }
    }

    // ---------- Tus datos (S34): exportar/importar, contraseña, reemplazo y copia de seguridad ----------
    await load('default');
    await waitH1('Hoy');
    await openSettings();
    await waitH1('Ajustes');
    await evaluate(
      `(() => { const b = Array.from(document.querySelectorAll('button.nav-row')).find((x) => x.textContent.includes('Tus datos')); if (!b) return false; b.click(); return true; })()`,
    );
    await waitH1('Tus datos');
    await waitFor(`document.querySelector('main .summary')?.textContent.includes('214')`, 3000);
    await check('Tus datos');
    const backupPhotoNote = await evaluate(`document.querySelector('#ex-f-d')?.textContent || ''`);
    if (!backupPhotoNote.includes('38 fotos') || !backupPhotoNote.includes('24 MB')) {
      failures.push({ name: 'Tus datos nota de fotos', issues: [backupPhotoNote] });
      console.log(`FAIL Tus datos nota de fotos\n     - ${backupPhotoNote}`);
    } else {
      console.log('OK   Tus datos nota de fotos  38 fotos y tamaño estimado');
    }
    // Password protection: validation, confirmation and encrypted export.
    await clickSelector('button[aria-labelledby="ex-p-l"]');
    await waitFor(`!!document.querySelector('#ex-pass')`, 1500);
    await check('Tus datos contraseña');
    await fill('#ex-pass', 'corta');
    await fill('#ex-pass-confirm', 'corta');
    await clickText('Exportar');
    await sleep(80);
    const shortPwdError = await evaluate(`document.querySelector('[role="alert"]')?.textContent || ''`);
    if (!shortPwdError.includes('8 caracteres')) {
      failures.push({ name: 'Tus datos contraseña corta', issues: [shortPwdError] });
      console.log(`FAIL Tus datos contraseña corta\n     - ${shortPwdError}`);
    } else {
      console.log('OK   Tus datos contraseña corta  se rechaza con mensaje');
    }
    await fill('#ex-pass', 'clave-segura-1');
    await fill('#ex-pass-confirm', 'clave-segura-1');
    await clickText('Exportar');
    await waitFor(`document.querySelector('[role="status"]')?.textContent.includes('Copia exportada')`, 3000);
    await check('Tus datos exportada');
    const skippedPhotoMessage = await evaluate(`document.querySelector('[role="status"]')?.textContent || ''`);
    if (!skippedPhotoMessage.includes('No se incluyeron 2 fotos dañadas')) {
      failures.push({ name: 'Tus datos fotos omitidas', issues: [skippedPhotoMessage] });
      console.log(`FAIL Tus datos fotos omitidas\n     - ${skippedPhotoMessage}`);
    } else {
      console.log('OK   Tus datos fotos omitidas  aviso de fotos dañadas');
    }
    const pwdCleared = await evaluate(`document.querySelector('#ex-pass')?.value === ''`);
    if (!pwdCleared) {
      failures.push({ name: 'Tus datos limpiar contraseña', issues: ['la contraseña no se limpió tras exportar'] });
      console.log('FAIL Tus datos limpiar contraseña');
    } else {
      console.log('OK   Tus datos limpiar contraseña  se borra después de exportar');
    }
    // Merge import from the picker preview.
    await clickText('Importar archivo');
    await waitH1('Importar');
    await waitFor(`document.querySelector('main .summary')?.textContent.includes('61')`, 3000);
    await check('Importar vista previa');
    const previewHelp = await evaluate(`document.querySelector('main .pending')?.textContent || ''`);
    if (!previewHelp.includes('61 comidas')) {
      failures.push({ name: 'Importar resumen', issues: [previewHelp] });
      console.log(`FAIL Importar resumen\n     - ${previewHelp}`);
    } else {
      console.log('OK   Importar resumen  «61 comidas» y modo fusionar por defecto');
    }
    await clickText('Importar');
    await waitH1('Tus datos');
    await waitFor(`document.body.textContent.includes('Copia fusionada')`, 3000);
    await check('Tus datos fusionada');
    // Replace flow: S17 confirmation, safe option first, Escape stays, danger replaces.
    await clickText('Importar archivo');
    await waitH1('Importar');
    await waitFor(`document.querySelector('main .summary')?.textContent.includes('61')`, 3000);
    await clickText('Reemplazar todo');
    await expectDialog(
      'Importar confirmar reemplazo',
      '¿Reemplazar todo lo que tienes?',
      'Mejor fusionar',
      'Sí, reemplazar',
    );
    await evaluate(
      `(() => { document.querySelector('[role="alertdialog"]').dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true })); return true; })()`,
    );
    await waitFor(`!document.querySelector('[role="alertdialog"]')`, 2000);
    await sleep(80);
    await clickText('Reemplazar todo');
    await expectDialog(
      'Importar confirmar reemplazo 2',
      '¿Reemplazar todo lo que tienes?',
      'Mejor fusionar',
      'Sí, reemplazar',
    );
    await clickText('Sí, reemplazar');
    await waitH1('Tus datos');
    await waitFor(`document.body.textContent.includes('Datos reemplazados') && document.body.textContent.includes('seguridad/')`, 4000);
    await check('Tus datos reemplazada');
    // Restore the automatic safety copy with confirmation.
    await clickText('Restaurar copia de seguridad');
    await expectDialog(
      'Tus datos confirmar restaurar',
      '¿Restaurar la copia de seguridad?',
      'Mejor no',
      'Sí, restaurar',
    );
    await evaluate(
      `(() => { document.querySelector('[role="alertdialog"]').dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true })); return true; })()`,
    );
    await waitFor(`!document.querySelector('[role="alertdialog"]')`, 2000);
    await sleep(80);
    await check('Tus datos restaurada conservada');

    // ---------- Historial (S29): periodos, gráfico hablado y filas ----------
    await load('default');
    await waitH1('Hoy');
    await clickSelector('button[aria-label="Historial"]');
    await waitDocTitle('Historial');
    await waitFor(`document.querySelector('main .summary')?.textContent.includes('de 14')`, 4000);
    await check('Historial');
    const histSummary = await evaluate(`document.querySelector('main .summary')?.textContent || ''`);
    for (const label of ['Días en meta', 'Días pasados', 'Promedio diario', 'Racha en meta']) {
      if (!histSummary.includes(label)) throw new Error(`Historial: falta resumen «${label}»`);
    }
    const histChartLabel = await evaluate(`document.querySelector('main .trend')?.getAttribute('aria-label') || ''`);
    if (!/Calorías diarias del .+ al .+; meta de [\d.]+ kcal; \d+ días? por encima de la meta/.test(histChartLabel)) {
      throw new Error(`Historial: aria-label del gráfico inesperado: ${histChartLabel}`);
    }
    const histRowLabel = await evaluate(`document.querySelector('main .hist-row')?.getAttribute('aria-label') || ''`);
    if (!/^\d+ de [a-záéíóú]+: (Sin registro|[\d.]+ kcal, (En meta|Pasaste \+\d+))$/.test(histRowLabel)) {
      throw new Error(`Historial: fila hablada inesperada: ${histRowLabel}`);
    }
    await clickText('7 días');
    await waitFor(`document.querySelector('main .summary')?.textContent.includes('de 7')`, 4000);
    await check('Historial 7 días');
    await clickText('30 días');
    await waitFor(`document.querySelector('main .summary')?.textContent.includes('de 30')`, 4000);
    await check('Historial 30 días');
    if (!(await evaluate(`(document.querySelector('main .hist-link')?.textContent || '').includes('Peso y medidas')`))) {
      throw new Error('Historial: falta el acceso «Peso y medidas»');
    }
    await clickSelector('main .hist-link .nav-row');
    await waitH1('Progreso');
    await waitFor(`Array.from(document.querySelectorAll('main [role="radio"]')).some((b) => b.textContent.trim() === '30 días')`, 2000);
    await clickText('90 días');
    await waitFor(`Array.from(document.querySelectorAll('main [role="radio"]')).some((b) => b.textContent.trim() === '90 días' && b.getAttribute('aria-checked') === 'true')`, 3000);
    await check('Progreso 90 días');
    await browserBack();
    await waitDocTitle('Historial');
    await clickText('Volver a Hoy');
    await waitH1('Hoy');

    await load('hist-empty');
    await waitH1('Hoy');
    await clickSelector('button[aria-label="Historial"]');
    await waitDocTitle('Historial');
    await waitFor(`document.querySelector('main .empty') !== null`, 4000);
    await check('Historial vacío');

    await load('default');
    await waitH1('Hoy');
    await clickSelector('button[aria-label="Rutina"]');
    await waitDocTitle('Rutina');
    await waitFor(`document.querySelector('main h1')?.textContent.includes('Full body en casa')`, 5000);
    await waitFor(`document.activeElement && document.activeElement.tagName === 'H1'`, 2000);
    await check('Rutina');
    await clickText('Actualizar rutina');
    await waitFor(`document.querySelector('main h1')?.textContent.includes('Rutina nueva de prueba')`, 5000);
    await waitFor(`document.activeElement && document.activeElement.tagName === 'H1'`, 2000);
    await check('Rutina borrador');
    await clickText('Conservar actual');
    await waitFor(`document.querySelector('main h1')?.textContent.includes('Full body en casa')`, 4000);
    await goBackHoy();

    // ---------- Rutina sin peso para cardio y movilidad (S22) ----------
    await load('rutina-sin-peso');
    await waitH1('Hoy');
    await clickSelector('button[aria-label="Rutina"]');
    await waitDocTitle('Rutina');
    await clickSelector('#routine-tab-0');
    await waitFor(`document.querySelectorAll('main .xcard:not(.xend)').length >= 5`, 4000);
    await waitFor(`document.activeElement && document.activeElement.tagName === 'H1'`, 2000);
    await check('Rutina sin peso');
    const routineRows = await evaluate(
      `(() => Array.from(document.querySelectorAll('main .xcard:not(.xend)')).map((row) => ({
        name: row.querySelector('.xtitle h3')?.textContent.trim() || '',
        dose: row.querySelector('.xdose b')?.textContent.trim() || '',
        rest: row.querySelector('.xdose .rest')?.textContent.trim() || '',
        aria: row.getAttribute('aria-label') || '',
        text: row.textContent.replace(/\\s+/g, ' ').trim(),
        inputs: Array.from(row.querySelectorAll('input')).map((i) => i.getAttribute('aria-label') || ''),
        chips: row.querySelectorAll('.setchips button').length,
      })))()`,
    );
    const loadCount = await evaluate(`document.querySelectorAll('main .load').length`);
    const sinPesoIssues = [];
    const findRow = (prefix) => routineRows.find((row) => row.name.startsWith(prefix));
    const bike = findRow('Bicicleta');
    const treadmill = findRow('Caminadora');
    const stretch = findRow('Estiramiento');
    const bridge = findRow('Puente');
    const press = findRow('Press banca');
    for (const [label, row] of [['Bicicleta', bike], ['Caminadora', treadmill], ['Estiramiento', stretch], ['Puente', bridge]]) {
      if (!row) {
        sinPesoIssues.push(`falta fila ${label}`);
        continue;
      }
      if (row.inputs.length !== 0) sinPesoIssues.push(`${label} muestra campo: ${JSON.stringify(row.inputs)}`);
      if (/kg|peso|kilo/i.test(`${row.aria} ${row.text}`)) {
        sinPesoIssues.push(`${label} menciona peso en texto/aria: ${JSON.stringify(row)}`);
      }
      if (row.chips < 1) sinPesoIssues.push(`${label} sin marcas de hecho`);
    }
    if (bike && bike.dose !== '45 min') sinPesoIssues.push(`Bicicleta dosis inesperada: ${bike.dose}`);
    if (treadmill && treadmill.dose !== '15 min') sinPesoIssues.push(`Caminadora dosis inesperada: ${treadmill.dose}`);
    for (const [label, row] of [['Bicicleta', bike], ['Caminadora', treadmill], ['Estiramiento', stretch]]) {
      if (row && row.rest) sinPesoIssues.push(`${label} muestra descanso: ${row.rest}`);
    }
    if (!press) {
      sinPesoIssues.push('falta fila Press banca');
    } else {
      if (press.inputs.length !== 1 || !press.inputs[0].includes('Peso en kilos de Press banca')) {
        sinPesoIssues.push(`Press banca sin campo kg esperado: ${JSON.stringify(press)}`);
      }
      if (press.dose !== '4 × 10') sinPesoIssues.push(`Press banca dosis inesperada: ${press.dose}`);
    }
    if (loadCount !== 1) sinPesoIssues.push(`campos de kg en pantalla: ${loadCount} (esperaba 1)`);
    if (sinPesoIssues.length) {
      failures.push({ name: 'Rutina sin peso cardio/movilidad', issues: sinPesoIssues });
      console.log(`FAIL Rutina sin peso cardio/movilidad\n     - ${sinPesoIssues.join('\n     - ')}`);
    } else {
      console.log('OK   Rutina sin peso cardio/movilidad  cardio, estiramiento y peso corporal sin kg; 45 min con unidad; fuerza conserva kg');
    }
    await goBackHoy();

    // Every weekday opens a different default tab: images must show there and after changing day.
    {
      const issues = [];
      const tabs = [];
      for (let weekday = 0; weekday < 7; weekday++) {
        await load('default', weekday);
        await waitH1('Hoy');
        await clickSelector('button[aria-label="Rutina"]');
        await waitDocTitle('Rutina');
        const loaded = `Array.from(document.querySelectorAll('main .xtrack .xcard')).length > 0 && document.querySelectorAll('main .xtrack .xcard:first-child .xframe img').length === 2`;
        if (!(await waitFor(loaded, 2000))) issues.push(`día ${weekday}: sin imágenes al abrir`);
        const selected = await evaluate(`Array.from(document.querySelectorAll('[id^="routine-tab-"]')).findIndex((t) => t.getAttribute('aria-selected') === 'true')`);
        tabs.push(selected);
        const other = selected === 0 ? 1 : 0;
        await clickSelector(`#routine-tab-${other}`);
        await waitFor(`document.querySelector('main .xtrack')?.getAttribute('aria-label') === 'Ejercicios del día ${other + 1}'`, 2000);
        if (!(await waitFor(loaded, 2000))) issues.push(`día ${weekday}: sin imágenes al pasar a la pestaña ${other + 1}`);
      }
      if (new Set(tabs).size < 4) issues.push(`pestañas abiertas por día inesperadas: ${tabs}`);
      if (issues.length) {
        failures.push({ name: 'Rutina imágenes por día', issues });
        console.log(`FAIL Rutina imágenes por día\n     - ${issues.join('\n     - ')}`);
      } else {
        console.log(`OK   Rutina imágenes por día  siete días, pestañas ${tabs}`);
      }
    }

    // ---------- S28: rutina en tarjetas, carrusel, imágenes y resolución ----------
    await load('default', 0);
    await waitH1('Hoy');
    await clickSelector('button[aria-label="Rutina"]');
    await waitDocTitle('Rutina');
    await waitFor(`document.querySelector('main h1')?.textContent.includes('Full body en casa')`, 5000);
    await clickSelector('#routine-tab-0');
    await waitFor(`document.querySelectorAll('main .xtrack .xcard').length === 4`, 4000);
    await waitFor(`document.querySelectorAll('main .xframe img').length >= 4`, 5000);
    await waitFor(`document.activeElement && document.activeElement.tagName === 'H1'`, 2000);
    const carouselInitial = await evaluate(`(() => {
      const track = document.querySelector('main .xtrack');
      const cards = Array.from(document.querySelectorAll('main .xtrack .xcard'));
      const count = document.querySelector('main .xcount');
      const prev = document.querySelector('main .xnav:not(.next)');
      const next = document.querySelector('main .xnav.next');
      const firstChips = document.querySelector('main .xtrack .xcard .setchips');
      const r = firstChips ? firstChips.getBoundingClientRect() : null;
      return {
        slides: cards.length,
        counter: (count?.textContent || '').replace(/\\s+/g, ' ').trim(),
        counterRole: count?.getAttribute('role') || '',
        counterLive: count?.getAttribute('aria-live') || '',
        dots: count?.querySelectorAll('.xdots span').length || 0,
        dotOn: count?.querySelectorAll('.xdots span.on').length || 0,
        prevDisabled: !!prev?.disabled,
        nextDisabled: !!next?.disabled,
        labels: cards.map((c) => c.getAttribute('aria-label') || ''),
        trackRole: track?.getAttribute('role') || '',
        trackLabel: track?.getAttribute('aria-label') || '',
        trackDesc: track?.getAttribute('aria-roledescription') || '',
        trackTabindex: track?.getAttribute('tabindex') || '',
        imgAlts: Array.from(document.querySelectorAll('main .xframe img')).map((i) => i.getAttribute('alt') || ''),
        card2Imgs: cards[2]?.querySelectorAll('.xframe img').length || 0,
        card2Frames: Array.from(cards[2]?.querySelectorAll('.xframe') || []).map((f) => f.textContent.trim()),
        imageCalls: (window.__exerciseImageCalls || []).map((c) => c.reference_id + ':' + c.frame),
        resolveCalls: window.__resolveRoutineCalls || 0,
        scrollY: window.scrollY,
        chipTop: r ? Math.round(r.top) : null,
        chipBottom: r ? Math.round(r.bottom) : null,
        innerHeight: window.innerHeight,
      };
    })()`);
    const carouselIssues = [];
    const expectLabels = [
      'Ejercicio 1 de 4: Press banca',
      'Ejercicio 2 de 4: Press militar',
      'Ejercicio 3 de 4: Plancha',
      'Final: progresión y ajustes',
    ];
    const expectCalls = ['press-banca:0', 'press-banca:1', 'press-militar:0', 'press-militar:1'];
    const expectAlts = [
      'Referencia: Press banca, inicio',
      'Referencia: Press banca, final',
      'Referencia: Press militar, inicio',
      'Referencia: Press militar, final',
    ];
    if (carouselInitial.slides !== 4) carouselIssues.push(`tarjetas: ${carouselInitial.slides}`);
    if (carouselInitial.counter !== '1 de 4') carouselIssues.push(`contador inicial: ${carouselInitial.counter}`);
    if (carouselInitial.counterRole !== 'status' || carouselInitial.counterLive !== 'polite') carouselIssues.push(`contador sin role=status/aria-live: ${carouselInitial.counterRole}/${carouselInitial.counterLive}`);
    if (carouselInitial.dots !== 4 || carouselInitial.dotOn !== 1) carouselIssues.push(`puntos: ${carouselInitial.dots}/${carouselInitial.dotOn}`);
    if (!carouselInitial.prevDisabled || carouselInitial.nextDisabled) carouselIssues.push(`botones iniciales: prev=${carouselInitial.prevDisabled} next=${carouselInitial.nextDisabled}`);
    if (JSON.stringify(carouselInitial.labels) !== JSON.stringify(expectLabels)) carouselIssues.push(`aria de tarjetas: ${JSON.stringify(carouselInitial.labels)}`);
    if (carouselInitial.trackRole !== 'region' || carouselInitial.trackLabel !== 'Ejercicios del día 1' || carouselInitial.trackDesc !== 'carrusel' || carouselInitial.trackTabindex !== '0') {
      carouselIssues.push(`pista: role=${carouselInitial.trackRole} label=${carouselInitial.trackLabel} desc=${carouselInitial.trackDesc} tabindex=${carouselInitial.trackTabindex}`);
    }
    const altSorted = [...carouselInitial.imgAlts].sort();
    if (JSON.stringify(altSorted) !== JSON.stringify([...expectAlts].sort())) carouselIssues.push(`alt de imágenes: ${JSON.stringify(carouselInitial.imgAlts)}`);
    if (carouselInitial.card2Imgs !== 0) carouselIssues.push(`tarjeta no adyacente cargó ${carouselInitial.card2Imgs} imágenes`);
    if (!carouselInitial.card2Frames.includes('Inicio') || !carouselInitial.card2Frames.includes('Final')) carouselIssues.push(`marcador no adyacente: ${JSON.stringify(carouselInitial.card2Frames)}`);
    const callSorted = [...carouselInitial.imageCalls].sort();
    if (JSON.stringify(callSorted) !== JSON.stringify([...expectCalls].sort())) carouselIssues.push(`llamadas de imagen iniciales: ${JSON.stringify(carouselInitial.imageCalls)}`);
    if (carouselInitial.resolveCalls !== 0) carouselIssues.push(`resolución inesperada con refs: ${carouselInitial.resolveCalls}`);
    if (!rootFont) {
      if (carouselInitial.scrollY !== 0) carouselIssues.push(`página desplazada al abrir: scrollY=${carouselInitial.scrollY}`);
      if (carouselInitial.chipTop === null || carouselInitial.chipTop < 0 || carouselInitial.chipBottom > carouselInitial.innerHeight) {
        carouselIssues.push(`marcas de la primera tarjeta fuera del primer pliegue: ${carouselInitial.chipTop}-${carouselInitial.chipBottom} de ${carouselInitial.innerHeight}`);
      }
    }
    if (carouselIssues.length) {
      failures.push({ name: 'Rutina tarjetas', issues: carouselIssues });
      console.log(`FAIL Rutina tarjetas\n     - ${carouselIssues.join('\n     - ')}`);
    } else {
      console.log('OK   Rutina tarjetas  carrusel, contador, puntos, aria, imágenes adyacentes y primer pliegue');
    }
    await check('Rutina tarjetas');

    // Navegación con botones y sincronía del scroll.
    await clickSelector('main .xnav.next');
    await waitFor(`(document.querySelector('main .xcount')?.textContent || '').replace(/\\s+/g, ' ').trim() === '2 de 4'`, 2000);
    await waitFor(`(() => { const t = document.querySelector('main .xtrack'); return Math.abs(t.scrollLeft - t.clientWidth) < 2; })()`, 2000);
    const afterNext = await evaluate(`(() => {
      const prev = document.querySelector('main .xnav:not(.next)');
      const next = document.querySelector('main .xnav.next');
      return { prev: !!prev?.disabled, next: !!next?.disabled, nextCalls: (window.__exerciseImageCalls || []).map((c) => c.reference_id + ':' + c.frame) };
    })()`);
    const navIssues = [];
    if (afterNext.prev || afterNext.next) navIssues.push(`botones en 2: prev=${afterNext.prev} next=${afterNext.next}`);
    if (!afterNext.nextCalls.includes('press-banca:0') || afterNext.nextCalls.filter((c) => c.startsWith('press-banca:')).length !== 2) navIssues.push(`recargó una referencia ya cargada: ${JSON.stringify(afterNext.nextCalls)}`);
    await clickSelector('main .xnav.next');
    await waitFor(`(document.querySelector('main .xcount')?.textContent || '').replace(/\\s+/g, ' ').trim() === '3 de 4'`, 2000);
    await clickSelector('main .xnav.next');
    await waitFor(`(document.querySelector('main .xcount')?.textContent || '').replace(/\\s+/g, ' ').trim() === '4 de 4'`, 2000);
    await waitFor(`(() => { const t = document.querySelector('main .xtrack'); return Math.abs(t.scrollLeft - 3 * t.clientWidth) < 2; })()`, 2000);
    const atEnd = await evaluate(`(() => {
      const prev = document.querySelector('main .xnav:not(.next)');
      const next = document.querySelector('main .xnav.next');
      const track = document.querySelector('main .xtrack');
      const cards = Array.from(document.querySelectorAll('main .xtrack .xcard'));
      return { prev: !!prev?.disabled, next: !!next?.disabled, counter: (document.querySelector('main .xcount')?.textContent || '').replace(/\\s+/g, ' ').trim(), finalText: cards[cards.length - 1]?.textContent.replace(/\\s+/g, ' ').trim() || '', track: track?.scrollLeft || 0 };
    })()`);
    if (atEnd.prev || !atEnd.next || atEnd.counter !== '4 de 4') navIssues.push(`final: prev=${atEnd.prev} next=${atEnd.next} counter=${atEnd.counter}`);
    if (!atEnd.finalText.includes('Progresión') || !atEnd.finalText.includes('Notas') || !atEnd.finalText.includes('Actualizar rutina')) navIssues.push(`tarjeta final incompleta: ${atEnd.finalText}`);

    // Teclado en la pista: Home/End/flechas.
    await evaluate(`document.querySelector('main .xtrack').focus(); true`);
    const pressKey = async (key) => evaluate(`(() => { document.querySelector('main .xtrack').dispatchEvent(new KeyboardEvent('keydown', { key: ${JSON.stringify(key)}, bubbles: true, cancelable: true })); return true; })()`);
    const counterNow = () => evaluate(`(document.querySelector('main .xcount')?.textContent || '').replace(/\\s+/g, ' ').trim()`);
    await pressKey('Home');
    await waitFor(`(document.querySelector('main .xcount')?.textContent || '').replace(/\\s+/g, ' ').trim() === '1 de 4'`, 2000);
    await waitFor(`(() => { const t = document.querySelector('main .xtrack'); return Math.abs(t.scrollLeft) < 2; })()`, 2000);
    await pressKey('End');
    await waitFor(`(document.querySelector('main .xcount')?.textContent || '').replace(/\\s+/g, ' ').trim() === '4 de 4'`, 2000);
    await pressKey('ArrowLeft');
    await waitFor(`(document.querySelector('main .xcount')?.textContent || '').replace(/\\s+/g, ' ').trim() === '3 de 4'`, 2000);
    await pressKey('ArrowRight');
    await waitFor(`(document.querySelector('main .xcount')?.textContent || '').replace(/\\s+/g, ' ').trim() === '4 de 4'`, 2000);
    const keyCounter = await counterNow();
    if (keyCounter !== '4 de 4') navIssues.push(`teclado terminó en ${keyCounter}`);
    if (navIssues.length) {
      failures.push({ name: 'Rutina carrusel navegación', issues: navIssues });
      console.log(`FAIL Rutina carrusel navegación\n     - ${navIssues.join('\n     - ')}`);
    } else {
      console.log('OK   Rutina carrusel navegación  botones, puntos, teclado y sincronía del scroll');
    }

    // Cambio de día y regeneración vuelven a la tarjeta 1.
    await clickSelector('#routine-tab-1');
    await waitFor(`document.querySelectorAll('main .xtrack .xcard').length === 2`, 3000);
    await waitFor(`(document.querySelector('main .xcount')?.textContent || '').replace(/\\s+/g, ' ').trim() === '1 de 2'`, 2000);
    const dayTwo = await evaluate(`(() => {
      const t = document.querySelector('main .xtrack');
      const first = document.querySelector('main .xtrack .xcard');
      return { counter: (document.querySelector('main .xcount')?.textContent || '').replace(/\\s+/g, ' ').trim(), scrollLeft: t?.scrollLeft || 0, label: first?.getAttribute('aria-label') || '' };
    })()`);
    const dayIssues = [];
    if (dayTwo.counter !== '1 de 2' || Math.abs(dayTwo.scrollLeft) > 2) dayIssues.push(`cambio de día no reinició: ${JSON.stringify(dayTwo)}`);
    if (dayTwo.label !== 'Ejercicio 1 de 2: Sentadilla') dayIssues.push(`aria de día 2: ${dayTwo.label}`);
    await clickSelector('#routine-tab-0');
    await waitFor(`(document.querySelector('main .xcount')?.textContent || '').replace(/\\s+/g, ' ').trim() === '1 de 4'`, 3000);
    // Regenerar y conservar la actual: vuelve a tarjeta 1.
    await clickSelector('main .xnav.next');
    await waitFor(`(document.querySelector('main .xcount')?.textContent || '').replace(/\\s+/g, ' ').trim() === '2 de 4'`, 2000);
    await clickText('Actualizar rutina');
    await waitFor(`document.querySelector('main h1')?.textContent.includes('Rutina nueva de prueba')`, 5000);
    await clickText('Conservar actual');
    await waitFor(`document.querySelector('main h1')?.textContent.includes('Full body en casa')`, 5000);
    await clickSelector('#routine-tab-0');
    await waitFor(`(document.querySelector('main .xcount')?.textContent || '').replace(/\\s+/g, ' ').trim() === '1 de 4'`, 3000);
    const afterRegen = await evaluate(`(() => { const t = document.querySelector('main .xtrack'); return { counter: (document.querySelector('main .xcount')?.textContent || '').replace(/\\s+/g, ' ').trim(), scrollLeft: t?.scrollLeft || 0 }; })()`);
    if (afterRegen.counter !== '1 de 4' || Math.abs(afterRegen.scrollLeft) > 2) dayIssues.push(`regenerar no reinició: ${JSON.stringify(afterRegen)}`);
    await waitFor(`document.activeElement && document.activeElement.tagName === 'H1'`, 2000);
    if (dayIssues.length) {
      failures.push({ name: 'Rutina carrusel reinicio', issues: dayIssues });
      console.log(`FAIL Rutina carrusel reinicio\n     - ${dayIssues.join('\n     - ')}`);
    } else {
      console.log('OK   Rutina carrusel reinicio  día y regeneración vuelven a la tarjeta 1');
    }
    await goBackHoy();

    // Imágenes sin conexión: marcador de posición, tarjeta usable.
    await load('rutina-imagenes-offline');
    await waitH1('Hoy');
    await clickSelector('button[aria-label="Rutina"]');
    await waitDocTitle('Rutina');
    await clickSelector('#routine-tab-0');
    await waitFor(`document.querySelectorAll('main .xtrack .xcard').length === 4`, 4000);
    await sleep(150);
    await waitFor(`document.activeElement && document.activeElement.tagName === 'H1'`, 2000);
    await check('Rutina imágenes sin conexión');
    const offlineImages = await evaluate(`(() => {
      const card = document.querySelector('main .xtrack .xcard');
      const frames = Array.from(card?.querySelectorAll('.xframe') || []);
      return {
        imgs: document.querySelectorAll('main .xframe img').length,
        labels: frames.map((f) => f.textContent.trim()),
        svgs: frames.filter((f) => !!f.querySelector('svg')).length,
        chips: card?.querySelectorAll('.setchips button').length || 0,
        calls: (window.__exerciseImageCalls || []).length,
        counter: (document.querySelector('main .xcount')?.textContent || '').replace(/\\s+/g, ' ').trim(),
      };
    })()`);
    const offlineIssues = [];
    if (offlineImages.imgs !== 0) offlineIssues.push(`imágenes cargadas sin red: ${offlineImages.imgs}`);
    if (offlineImages.svgs !== 2 || !offlineImages.labels.includes('Inicio') || !offlineImages.labels.includes('Final')) offlineIssues.push(`marcador inesperado: ${JSON.stringify(offlineImages)}`);
    if (offlineImages.chips !== 4 || offlineImages.counter !== '1 de 4') offlineIssues.push(`tarjeta bloqueada: ${JSON.stringify(offlineImages)}`);
    if (offlineIssues.length) {
      failures.push({ name: 'Rutina imágenes marcador', issues: offlineIssues });
      console.log(`FAIL Rutina imágenes marcador\n     - ${offlineIssues.join('\n     - ')}`);
    } else {
      console.log('OK   Rutina imágenes marcador  sin red muestra icono y etiquetas, tarjeta usable');
    }
    await goBackHoy();

    // Resolución de referencias: una llamada, refresca la rutina y carga imágenes.
    await load('rutina-sin-refs');
    await waitH1('Hoy');
    await clickSelector('button[aria-label="Rutina"]');
    await waitDocTitle('Rutina');
    await clickSelector('#routine-tab-0');
    await waitFor(`document.querySelectorAll('main .xtrack .xcard').length === 4`, 4000);
    await waitFor(`(window.__resolveRoutineCalls || 0) === 1`, 3000);
    await waitFor(`document.querySelectorAll('main .xframe img').length >= 4`, 5000);
    await sleep(150);
    const resolvedRoutine = await evaluate(`({
      resolveCalls: window.__resolveRoutineCalls || 0,
      imgs: document.querySelectorAll('main .xframe img').length,
      imageCalls: (window.__exerciseImageCalls || []).map((c) => c.reference_id + ':' + c.frame),
    })`);
    const resolveIssues = [];
    if (resolvedRoutine.resolveCalls !== 1) resolveIssues.push(`llamadas de resolución: ${resolvedRoutine.resolveCalls}`);
    if (resolvedRoutine.imgs < 4 || !resolvedRoutine.imageCalls.some((c) => c.startsWith('resolved-'))) resolveIssues.push(`no refrescó ni cargó imágenes: ${JSON.stringify(resolvedRoutine)}`);
    if (resolveIssues.length) {
      failures.push({ name: 'Rutina resolución de referencias', issues: resolveIssues });
      console.log(`FAIL Rutina resolución de referencias\n     - ${resolveIssues.join('\n     - ')}`);
    } else {
      console.log('OK   Rutina resolución de referencias  una sola llamada, refresca y carga imágenes');
    }
    await goBackHoy();

    // Resolución fallida: silenciosa, una sola llamada, rutina usable.
    await load('rutina-resolve-fail');
    await waitH1('Hoy');
    await clickSelector('button[aria-label="Rutina"]');
    await waitDocTitle('Rutina');
    await clickSelector('#routine-tab-0');
    await waitFor(`document.querySelectorAll('main .xtrack .xcard').length === 4`, 4000);
    await sleep(250);
    await waitFor(`document.activeElement && document.activeElement.tagName === 'H1'`, 2000);
    await check('Rutina resolución fallida');
    const failedResolve = await evaluate(`({
      resolveCalls: window.__resolveRoutineCalls || 0,
      imgs: document.querySelectorAll('main .xframe img').length,
      placeholders: document.querySelectorAll('main .xframe svg').length,
      cards: document.querySelectorAll('main .xtrack .xcard').length,
      alerts: Array.from(document.querySelectorAll('main [role="alert"]')).map((a) => a.textContent.trim()),
    })`);
    const failedResolveIssues = [];
    if (failedResolve.resolveCalls !== 1) failedResolveIssues.push(`llamadas de resolución fallida: ${failedResolve.resolveCalls}`);
    if (failedResolve.imgs !== 0 || failedResolve.placeholders < 6 || failedResolve.cards !== 4) failedResolveIssues.push(`rutina tras fallo inesperada: ${JSON.stringify(failedResolve)}`);
    if (failedResolve.alerts.length) failedResolveIssues.push(`error visible inesperado: ${JSON.stringify(failedResolve.alerts)}`);
    if (failedResolveIssues.length) {
      failures.push({ name: 'Rutina resolución fallida silenciosa', issues: failedResolveIssues });
      console.log(`FAIL Rutina resolución fallida silenciosa\n     - ${failedResolveIssues.join('\n     - ')}`);
    } else {
      console.log('OK   Rutina resolución fallida silenciosa  una llamada, sin error visible, marcadores');
    }
    await goBackHoy();

    // ---------- Texto, Analizando, Revisa y guarda ----------
    await load('analyze-ok');
    await waitH1('Hoy');
    await clickSelector('button[aria-label="Escribir comida"]');
    await waitH1('Nueva comida');
    await check('Texto');
    await fill('#meal-text', 'Batido de frutos rojos con yogur griego');
    await clickText('Estimar comida');
    const sawAnalyzing = await waitFor(
      `!!Array.from(document.querySelectorAll('main .status h2')).find((h) => h.textContent.includes('Identificando alimentos'))`,
      1200,
    );
    if (!sawAnalyzing) throw new Error('No se vio la pantalla Analizando');
    await waitFor(`document.activeElement && document.activeElement.tagName === 'H1'`, 2000);
    await check('Analizando');
    await waitH1('Revisa y guarda', 7000);
    await check('Revisa y guarda');
    const sourceChips = await evaluate(
      `Array.from(document.querySelectorAll('main .source-chip')).map((c) => c.textContent.trim())`,
    );
    if (!sourceChips.includes('Investigado') || !sourceChips.includes('Estimado')) {
      failures.push({ name: 'Revisa marcas de fuente', issues: [`chips=${JSON.stringify(sourceChips)}`] });
      console.log(`FAIL Revisa marcas de fuente\n     - chips=${JSON.stringify(sourceChips)}`);
    } else {
      console.log(`OK   Revisa marcas de fuente  ${sourceChips.join(', ')}`);
    }
    await clickSelector('main .source-details summary');
    const sourceTitleShown = await waitFor(
      `(() => {
        const d = document.querySelector('main .source-details');
        return !!d && d.open && (d.querySelector('.source-title')?.textContent || '').includes('Tabla nutricional');
      })()`,
      2000,
    );
    if (!sourceTitleShown) {
      failures.push({ name: 'Revisa fuente título', issues: ['el toque en Investigado no mostró el título'] });
      console.log('FAIL Revisa fuente título\n     - no se mostró el título de la fuente');
    } else {
      console.log('OK   Revisa fuente título  "Tabla nutricional"');
    }
    await clickSelector('main .source-details summary');
    const firstGrams = `main .item input`;
    await fill(firstGrams, '200');
    await sleep(120);
    const changedLabel = await evaluate(
      `document.querySelector('main .item')?.getAttribute('aria-label') || ''`,
    );
    if (!changedLabel.includes('modificado sin guardar')) {
      failures.push({
        name: 'Revisa cambio sin guardar',
        issues: [`falta descripción de modificado: ${changedLabel}`],
      });
      console.log(`FAIL Revisa cambio sin guardar\n     - falta descripción de modificado: ${changedLabel}`);
    } else {
      console.log(`OK   Revisa cambio sin guardar  "${changedLabel}"`);
    }
    await check('Revisa y guarda modificado');
    await clickText('Guardar comida');
    await waitH1('Hoy');
    const announced = await waitFor(
      `document.querySelector('#live-region')?.textContent.includes('Comida guardada')`,
      2000,
    );
    if (!announced) {
      failures.push({ name: 'Anuncio guardado', issues: ['no se anunció Comida guardada'] });
      console.log('FAIL Anuncio guardado\n     - no se anunció Comida guardada');
    } else {
      console.log('OK   Anuncio guardado  "Comida guardada"');
    }

    // ---------- Revisa y guarda con unidad mixta (agua ml, arroz g) ----------
    await load('analyze-mixed');
    await waitH1('Hoy');
    await clickSelector('button[aria-label="Escribir comida"]');
    await waitH1('Nueva comida');
    await fill('#meal-text', 'Agua y arroz');
    await clickText('Estimar comida');
    await waitH1('Revisa y guarda', 7000);
    const mixedRows = await evaluate(
      `(() => Array.from(document.querySelectorAll('main .item')).map((el) => {
        const input = el.querySelector('input');
        const suffix = el.querySelector('.grams > span:last-child')?.textContent.trim() || '';
        return {
          text: el.textContent.replace(/\\s+/g, ' ').trim(),
          aria: el.getAttribute('aria-label') || '',
          inputAria: input?.getAttribute('aria-label') || '',
          suffix,
          html: el.innerHTML,
        };
      }))()`,
    );
    const waterRow = mixedRows.find((r) => r.text.includes('Agua'));
    const riceRow = mixedRows.find((r) => r.text.includes('Arroz'));
    const mixedIssues = [];
    if (!waterRow) mixedIssues.push('no encontré la fila de Agua');
    if (!riceRow) mixedIssues.push('no encontré la fila de Arroz');
    if (waterRow) {
      if (waterRow.suffix !== 'ml') mixedIssues.push(`sufijo de agua: ${JSON.stringify(waterRow.suffix)}`);
      if (!waterRow.inputAria.startsWith('Mililitros de Agua')) {
        mixedIssues.push(`aria-label input agua: ${waterRow.inputAria}`);
      }
      if (!/mililitros/i.test(waterRow.aria)) mixedIssues.push(`aria-label fila agua: ${waterRow.aria}`);
      if (/gramos/i.test(waterRow.text + waterRow.aria + waterRow.inputAria + waterRow.html)) {
        mixedIssues.push(`la fila de agua todavía dice Gramos: ${waterRow.text}`);
      }
    }
    if (riceRow) {
      if (riceRow.suffix !== 'g') mixedIssues.push(`sufijo de arroz: ${JSON.stringify(riceRow.suffix)}`);
      if (riceRow.inputAria !== 'Gramos de Arroz') {
        mixedIssues.push(`aria-label input arroz: ${riceRow.inputAria}`);
      }
      if (!/gramos/i.test(riceRow.aria)) mixedIssues.push(`aria-label fila arroz: ${riceRow.aria}`);
    }
    if (mixedIssues.length) {
      failures.push({ name: 'Revisa unidad mixta', issues: mixedIssues });
      console.log(`FAIL Revisa unidad mixta\n     - ${mixedIssues.join('\n     - ')}`);
    } else {
      console.log('OK   Revisa unidad mixta  agua=ml arroz=g');
    }

    // ---------- S25: investigación web apagada = comportamiento anterior ----------
    await load('research-off');
    await waitH1('Hoy');
    await clickSelector('button[aria-label="Escribir comida"]');
    await waitH1('Nueva comida');
    await fill('#meal-text', 'Arroz con pollo');
    await clickText('Estimar comida');
    await waitH1('Revisa y guarda', 7000);
    await check('Revisa sin investigación web');
    const legacyChips = await evaluate(`document.querySelectorAll('main .source-chip').length`);
    if (legacyChips !== 0) {
      failures.push({ name: 'Revisa sin investigación web', issues: [`chips=${legacyChips}`] });
      console.log(`FAIL Revisa sin investigación web\n     - aparecieron ${legacyChips} marcas`);
    } else {
      console.log('OK   Revisa sin investigación web  sin marcas de fuente');
    }

    // ---------- Detalle de comida guardada con un alimento en ml ----------
    await load('detail-ml');
    await waitH1('Hoy');
    await clickSelector('.line');
    await waitDocTitle('Detalle de la comida');
    const detailRows = await evaluate(
      `(() => Array.from(document.querySelectorAll('main .item')).map((el) => ({
        text: el.textContent.replace(/\\s+/g, ' ').trim(),
        aria: el.getAttribute('aria-label') || '',
      })))()`,
    );
    const detailWater = detailRows.find((r) => r.text.includes('Agua'));
    const detailRice = detailRows.find((r) => r.text.includes('Arroz'));
    const detailIssues = [];
    if (!detailWater) detailIssues.push('no encontré la fila de Agua');
    if (!detailRice) detailIssues.push('no encontré la fila de Arroz');
    if (detailWater) {
      if (!detailWater.text.includes('250 ml')) detailIssues.push(`fila agua sin 250 ml: ${detailWater.text}`);
      if (!/mililitros/i.test(detailWater.aria)) detailIssues.push(`aria-label detalle agua: ${detailWater.aria}`);
      if (/gramos/i.test(detailWater.text + detailWater.aria)) {
        detailIssues.push(`el detalle del agua todavía dice Gramos: ${detailWater.text}`);
      }
    }
    if (detailRice && !detailRice.text.includes('300 g')) {
      detailIssues.push(`fila arroz sin 300 g: ${detailRice.text}`);
    }
    if (detailIssues.length) {
      failures.push({ name: 'Detalle unidad ml', issues: detailIssues });
      console.log(`FAIL Detalle unidad ml\n     - ${detailIssues.join('\n     - ')}`);
    } else {
      console.log('OK   Detalle unidad ml  agua=250 ml arroz=300 g');
    }
    // ---------- S26: visor de foto a pantalla completa ----------
    await clickSelector('.photo-open');
    const viewerOpened = await waitFor(
      `document.title.includes('Foto de la comida') && !!document.querySelector('main[data-viewer="true"] h1')`,
      4000,
    );
    if (!viewerOpened) throw new Error('No se abrió el visor de foto');
    await sleep(120);
    const viewerInit = await evaluate(
      `(() => {
        const btns = Array.from(document.querySelectorAll('main .viewer-actions button'));
        const active = document.activeElement;
        return {
          labels: btns.map((b) => (b.textContent || '').replace(/\\s+/g, ' ').trim()),
          focused: active ? (active.textContent || '').replace(/\\s+/g, ' ').trim() : '',
          inMain: !!(active && active.closest('main[data-viewer="true"]')),
        };
      })()`,
    );
    const viewerIssues = [];
    if (JSON.stringify(viewerInit.labels) !== JSON.stringify(['Guardar en la galería', 'Compartir', 'Cerrar'])) {
      viewerIssues.push(`botones del visor: ${JSON.stringify(viewerInit.labels)}`);
    }
    if (viewerInit.focused !== 'Cerrar' || !viewerInit.inMain) {
      viewerIssues.push(`foco inicial del visor: ${JSON.stringify(viewerInit.focused)}`);
    }
    if (viewerIssues.length) {
      failures.push({ name: 'Visor foto', issues: viewerIssues });
      console.log(`FAIL Visor foto\n     - ${viewerIssues.join('\n     - ')}`);
    } else {
      console.log('OK   Visor foto  botones y foco inicial en Cerrar');
    }
    await check('Foto visor');
    const trapSeq = await evaluate(
      `(() => {
        const press = (key, shift) => {
          const target = document.activeElement || document.body;
          target.dispatchEvent(new KeyboardEvent('keydown', { key, shiftKey: !!shift, bubbles: true, cancelable: true }));
        };
        const label = () => (document.activeElement?.textContent || '').replace(/\\s+/g, ' ').trim();
        const seq = [];
        press('Tab', false); seq.push(label());
        press('Tab', false); seq.push(label());
        press('Tab', false); seq.push(label());
        press('Tab', true); seq.push(label());
        return seq;
      })()`,
    );
    if (JSON.stringify(trapSeq) !== JSON.stringify(['Guardar en la galería', 'Compartir', 'Cerrar', 'Compartir'])) {
      failures.push({ name: 'Visor foco atrapado', issues: [`secuencia de Tab: ${JSON.stringify(trapSeq)}`] });
      console.log(`FAIL Visor foco atrapado\n     - secuencia de Tab: ${JSON.stringify(trapSeq)}`);
    } else {
      console.log('OK   Visor foco atrapado  Tab cicla entre los tres botones');
    }
    await clickText('Guardar en la galería');
    const photoSaved = await waitFor(
      `(document.querySelector('#live-region')?.textContent || '').includes('Foto guardada') && Array.from(document.querySelectorAll('main [role="status"]')).some((e) => e.textContent.includes('Foto guardada'))`,
      2500,
    );
    if (!photoSaved) {
      failures.push({ name: 'Visor guardar foto', issues: ['no se confirmó Foto guardada'] });
      console.log('FAIL Visor guardar foto\n     - no se confirmó Foto guardada');
    } else {
      console.log('OK   Visor guardar foto  "Foto guardada"');
    }
    await clickText('Compartir');
    const shared = await waitFor(
      `window.__photoCalls && window.__photoCalls.save >= 1 && window.__photoCalls.share >= 1`,
      2000,
    );
    if (!shared) {
      failures.push({ name: 'Visor compartir foto', issues: ['no se invocó share_photo'] });
      console.log('FAIL Visor compartir foto\n     - no se invocó share_photo');
    } else {
      console.log('OK   Visor compartir foto  share_photo invocado');
    }
    await evaluate(
      `(() => {
        const target = document.activeElement || document.body;
        target.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
        return true;
      })()`,
    );
    await waitDocTitle('Detalle de la comida');
    await clickSelector('.photo-open');
    await waitFor(
      `document.title.includes('Foto de la comida') && !!document.querySelector('main[data-viewer="true"] h1')`,
      4000,
    );
    await sleep(100);
    await browserBack();
    await waitDocTitle('Detalle de la comida');
    await clickText('Volver');
    await waitH1('Hoy');

    // ---------- Errores de análisis ----------
    for (const [scenario, name, expected] of [
      ['analyze-network', 'Error sin red', 'Sin conexión'],
      ['analyze-api', 'Error API', 'Gemini rechazó la clave'],
      ['analyze-bad', 'Error ilegible', 'No pude leer la respuesta'],
    ]) {
      await load(scenario);
      await waitH1('Hoy');
      await clickSelector('button[aria-label="Escribir comida"]');
      await waitH1('Nueva comida');
      await fill('#meal-text', 'Una manzana');
      await clickText('Estimar comida');
      await waitFor(
        `!!Array.from(document.querySelectorAll('[role="alert"]')).find((e) => e.textContent.includes(${JSON.stringify(expected)}))`,
        5000,
      );
      await waitFor(`document.activeElement && document.activeElement.tagName === 'H1'`, 2000);
      await check(name);
    }

    // ---------- Escanear, Buscando, Producto con nombre largo y foto ----------
    await load('product-long');
    await waitH1('Hoy');
    await openTodayBarcode();
    await check('Escanear');
    await clickText('Número');
    await waitH1('Número del código');
    await check('Código manual');
    await fill('#bc', '7702004003508');
    await clickText('Buscar producto');
    const sawSearching = await waitFor(
      `document.querySelector('main h1')?.textContent.includes('Buscando producto')`,
      1200,
    );
    if (!sawSearching) throw new Error('No se vio la pantalla Buscando');
    await waitFor(`document.activeElement && document.activeElement.tagName === 'H1'`, 2000);
    await check('Buscando');
    await waitDocTitle('Producto', 6000);
    const longH1 = await waitFor(
      `(document.querySelector('main h1')?.textContent || '').length > 80`,
      4000,
    );
    if (!longH1) throw new Error('El producto largo no mostró su nombre completo en h1');
    await check('Producto nombre largo');
    const productH1 = await evaluate(`document.querySelector('main h1')?.textContent || ''`);
    if (productH1.includes('…') || productH1.trim().length < 100) {
      failures.push({ name: 'Producto nombre completo', issues: [`h1 truncado: ${productH1}`] });
      console.log(`FAIL Producto nombre completo\n     - h1 truncado: ${productH1}`);
    } else {
      console.log(`OK   Producto nombre completo (${productH1.trim().length} caracteres)`);
    }

    // ---------- Producto sin datos, Etiqueta, Manual ----------
    await load('product-missing');
    await waitH1('Hoy');
    await openTodayBarcode();
    await goManualCodeAndSearch('7702004003508');
    await waitDocTitle('Producto', 6000);
    await waitFor(`document.querySelector('main h1')?.textContent.includes('Producto')`, 3000);
    await waitFor(`document.activeElement && document.activeElement.tagName === 'H1'`, 2000);
    await check('Producto sin datos');
    await setFile('input[aria-label="Elegir foto de la etiqueta nutricional"]');
    await waitH1('Leyendo etiqueta', 5000);
    await check('Etiqueta');
    await waitH1('Datos del producto', 5000);
    await check('Manual');
    await clickText('Mililitros (ml)');
    await sleep(80);
    const manualMl = await evaluate(
      `(() => {
        const btns = Array.from(document.querySelectorAll('.seg[aria-labelledby="mu-label"] button'));
        const gBtn = btns.find((b) => b.textContent.trim() === 'Gramos (g)');
        const mlBtn = btns.find((b) => b.textContent.trim() === 'Mililitros (ml)');
        const kcal = document.querySelector('#pk');
        const serving = document.querySelector('#pp');
        const help = document.querySelector('#mu-help');
        const label = document.querySelector('label[for="pk"]');
        return {
          gPressed: gBtn?.getAttribute('aria-pressed') || '',
          mlPressed: mlBtn?.getAttribute('aria-pressed') || '',
          kcalLabel: label?.textContent || '',
          kcalAria: kcal?.getAttribute('aria-label') || '',
          servingSuffix: serving?.parentElement?.querySelector('.suffix')?.textContent || '',
          help: help?.textContent || '',
          saysPor100g: /Calorías por 100 g/.test(document.querySelector('main')?.textContent || ''),
        };
      })()`,
    );
    const manualIssues = [];
    if (manualMl.mlPressed !== 'true' || manualMl.gPressed !== 'false') {
      manualIssues.push(`aria-pressed g/ml: ${manualMl.gPressed}/${manualMl.mlPressed}`);
    }
    if (manualMl.kcalLabel !== 'Calorías por 100 ml' || manualMl.kcalAria !== 'Calorías por 100 ml') {
      manualIssues.push(`etiqueta kcal: ${manualMl.kcalLabel} / ${manualMl.kcalAria}`);
    }
    if (manualMl.servingSuffix !== 'ml') manualIssues.push(`sufijo porción: ${JSON.stringify(manualMl.servingSuffix)}`);
    if (!manualMl.help.includes('Elige ml para bebidas y líquidos.')) {
      manualIssues.push(`ayuda Medida: ${manualMl.help}`);
    }
    if (manualMl.saysPor100g) manualIssues.push('el formulario todavía muestra Calorías por 100 g');
    if (manualIssues.length) {
      failures.push({ name: 'Manual unidad ml', issues: manualIssues });
      console.log(`FAIL Manual unidad ml\n     - ${manualIssues.join('\n     - ')}`);
    } else {
      console.log('OK   Manual unidad ml  selector + etiquetas por 100 ml');
    }
    await check('Manual ml');
    await fill('#pn', 'Jugo de naranja');
    await fill('#pk', '45');
    await fill('#pp', '250');
    await clickText('Guardar y usar');
    await waitH1('Jugo de naranja', 6000);
    const savedManual = await evaluate(
      `(() => ({
        per100: document.querySelector('main .per100')?.textContent.replace(/\\s+/g, ' ').trim() || '',
        inputAria: document.querySelector('.grams-row input')?.getAttribute('aria-label') || '',
        suffix: document.querySelector('.grams-row .grams > span:last-child')?.textContent.trim() || '',
      }))()`,
    );
    const savedManualIssues = [];
    if (!savedManual.per100.includes('por 100 ml')) savedManualIssues.push(`per100: ${savedManual.per100}`);
    if (savedManual.per100.includes('por 100 g')) savedManualIssues.push(`per100 todavía g: ${savedManual.per100}`);
    if (savedManual.inputAria !== 'Mililitros de Jugo de naranja') {
      savedManualIssues.push(`aria-label cantidad: ${savedManual.inputAria}`);
    }
    if (savedManual.suffix !== 'ml') savedManualIssues.push(`sufijo cantidad: ${JSON.stringify(savedManual.suffix)}`);
    if (savedManualIssues.length) {
      failures.push({ name: 'Manual ml guardado', issues: savedManualIssues });
      console.log(`FAIL Manual ml guardado\n     - ${savedManualIssues.join('\n     - ')}`);
    } else {
      console.log('OK   Manual ml guardado  producto en ml');
    }

    // ---------- Producto líquido desde código de barras ----------
    await load('product-liquid');
    await waitH1('Hoy');
    await openTodayBarcode();
    await goManualCodeAndSearch('7702004003508');
    await waitDocTitle('Producto', 6000);
    await waitFor(`document.querySelector('main h1')?.textContent.includes('Jugo de naranja')`, 4000);
    const liquid = await evaluate(
      `(() => ({
        per100: document.querySelector('main .per100')?.textContent.replace(/\\s+/g, ' ').trim() || '',
        inputAria: document.querySelector('.grams-row input')?.getAttribute('aria-label') || '',
        suffix: document.querySelector('.grams-row .grams > span:last-child')?.textContent.trim() || '',
        options: Array.from(document.querySelectorAll('.amount .seg button')).map((b) => b.textContent.trim()),
        body: document.querySelector('main')?.textContent || '',
        live: document.querySelector('#live-region')?.textContent || '',
      }))()`,
    );
    const liquidIssues = [];
    if (!liquid.per100.includes('por 100 ml')) liquidIssues.push(`per100: ${liquid.per100}`);
    if (liquid.per100.includes('por 100 g')) liquidIssues.push(`per100 dice g: ${liquid.per100}`);
    if (liquid.inputAria !== 'Mililitros de Jugo de naranja') {
      liquidIssues.push(`aria-label cantidad: ${liquid.inputAria}`);
    }
    if (liquid.suffix !== 'ml') liquidIssues.push(`sufijo cantidad: ${JSON.stringify(liquid.suffix)}`);
    if (!liquid.options.some((o) => o.includes('ml'))) liquidIssues.push(`opciones: ${JSON.stringify(liquid.options)}`);
    if (!liquid.live.includes('por 100 mililitros')) liquidIssues.push(`anuncio: ${liquid.live}`);
    if (/por 100 g/.test(liquid.body)) liquidIssues.push('el producto líquido todavía dice por 100 g');
    if (liquidIssues.length) {
      failures.push({ name: 'Producto líquido', issues: liquidIssues });
      console.log(`FAIL Producto líquido\n     - ${liquidIssues.join('\n     - ')}`);
    } else {
      console.log('OK   Producto líquido  por 100 ml + sufijo ml');
    }
    await clickText('Revisar y guardar');
    await waitH1('Revisa y guarda', 6000);
    const liquidReview = await evaluate(
      `(() => {
        const el = document.querySelector('main .item');
        const input = el?.querySelector('input');
        return {
          text: el?.textContent.replace(/\\s+/g, ' ').trim() || '',
          inputAria: input?.getAttribute('aria-label') || '',
          suffix: el?.querySelector('.grams > span:last-child')?.textContent.trim() || '',
          aria: el?.getAttribute('aria-label') || '',
        };
      })()`,
    );
    const liquidReviewIssues = [];
    if (!liquidReview.inputAria.startsWith('Mililitros de Jugo de naranja')) {
      liquidReviewIssues.push(`aria-label revisión: ${liquidReview.inputAria}`);
    }
    if (liquidReview.suffix !== 'ml') liquidReviewIssues.push(`sufijo revisión: ${JSON.stringify(liquidReview.suffix)}`);
    if (/gramos/i.test(liquidReview.text + liquidReview.inputAria + liquidReview.aria)) {
      liquidReviewIssues.push(`revisión líquida todavía dice Gramos: ${liquidReview.text}`);
    }
    if (liquidReviewIssues.length) {
      failures.push({ name: 'Revisa líquido', issues: liquidReviewIssues });
      console.log(`FAIL Revisa líquido\n     - ${liquidReviewIssues.join('\n     - ')}`);
    } else {
      console.log('OK   Revisa líquido  Mililitros de Jugo de naranja');
    }

    // ---------- Texto sin modelo de voz: Dictar parece deshabilitado pero avisa y lleva a Dictado de voz ----------
    await load('default');
    await waitH1('Hoy');
    await clickSelector('button[aria-label="Escribir comida"]');
    await waitH1('Nueva comida');
    await clickText('Dictar');
    const sawNoModel = await waitFor(
      `!!Array.from(document.querySelectorAll('main p')).find((p) => p.textContent.includes('Descarga un modelo de voz para dictar.'))`,
      2500,
    );
    if (!sawNoModel) throw new Error('No se mostró el aviso de modelo de voz no descargado');
    const noModelState = await evaluate(`(() => {
      const btn = document.querySelector('button[aria-label="Dictar con la voz"]');
      return {
        ariaDisabled: btn?.getAttribute('aria-disabled'),
        style: btn?.getAttribute('style') || '',
        hasGo: !!Array.from(document.querySelectorAll('main button')).find((b) => b.textContent.trim() === 'Ir a Dictado de voz'),
        recording: !!document.querySelector('main .recording'),
      };
    })()`);
    if (noModelState.ariaDisabled !== 'true' || !noModelState.style.includes('opacity') || !noModelState.hasGo || noModelState.recording) {
      failures.push({ name: 'Dictar sin modelo', issues: [JSON.stringify(noModelState)] });
      console.log(`FAIL Dictar sin modelo\n     - ${JSON.stringify(noModelState)}`);
    } else {
      console.log('OK   Dictar sin modelo  aspecto deshabilitado, aviso visible y botón Ir a Dictado de voz');
    }
    await check('Texto sin modelo de voz');
    await clickText('Ir a Dictado de voz');
    await waitDocTitle('Dictado de voz');
    await check('Dictado de voz sin modelos');
    await clickSelector('button[aria-label="Volver"]');
    await waitH1('Nueva comida');
    await clickText('Cancelar');
    await waitH1('Hoy');

    // ---------- Dictado de voz (solo si el build incluye la feature) ----------
    await load('dictation-denied');
    await waitH1('Hoy');
    await clickSelector('button[aria-label="Escribir comida"]');
    await waitH1('Nueva comida');
    const dictationEnabled = await evaluate(
      `!!document.querySelector('button[aria-label="Dictar con la voz"]')`,
    );
    if (!dictationEnabled) {
      failures.push({
        name: 'Dictado activo',
        issues: ['el botón «Dictar con la voz» no aparece en el build con la feature dictation por defecto'],
      });
      console.log('FAIL Dictado activo\n     - el botón «Dictar con la voz» no aparece en el build');
      await check('Texto sin dictado');
    } else {
      const { spawnSync } = await import('node:child_process');
      const grepCount = (pattern) => {
        const res = spawnSync('grep', ['-racE', pattern, DIST], { encoding: 'utf8' });
        const out = (res.stdout || '').trim();
        if (!out) return 0;
        return out.split('\n').reduce((n, line) => n + Number(line.split(':').pop() || 0), 0);
      };
      const bundleChecks = [
        ['AudioContext', 'AudioContext'],
        ['Dictar con la voz', 'Dictar con la voz'],
        ['transcribe_audio', 'transcribe_audio'],
        ['SomaRecProcessor', 'SomaRecProcessor'],
        ['stt_model_test', 'stt_model_test'],
      ];
      const bundleIssues = [];
      for (const [label, pattern] of bundleChecks) {
        if (grepCount(pattern) === 0) bundleIssues.push(`${label} no aparece en ui/dist`);
      }
      if (bundleIssues.length) {
        failures.push({ name: 'Bundle con dictado', issues: bundleIssues });
        console.log(`FAIL Bundle con dictado\n     - ${bundleIssues.join('\n     - ')}`);
      } else {
        console.log('OK   Bundle con dictado  AudioContext, Dictar con la voz, transcribe_audio, SomaRecProcessor y stt_model_test presentes');
      }
      // ---------- Dictado de voz: sin micrófono, grabando, transcribiendo, diálogo ----------
      await load('dictation-denied');
      await waitH1('Hoy');
      await clickSelector('button[aria-label="Escribir comida"]');
      await waitH1('Nueva comida');
      await check('Texto');
      await clickText('Dictar');
      const sawNoMic = await waitFor(
        `!!document.querySelector('main .notice[role="alert"] h2') && document.querySelector('main .notice h2').textContent.includes('Falta permiso para el micrófono')`,
        5000,
      );
      if (!sawNoMic) throw new Error('No se vio la pantalla sin permiso de micrófono');
      await waitFor(`document.activeElement && document.activeElement.tagName === 'H1'`, 2500);
      await sleep(80);
      await check('Dictado sin micrófono');
      await clickText('Escribir con el teclado');
      const keyboardFocus = await waitFor(
        `document.activeElement && document.activeElement.id === 'meal-text'`,
        2500,
      );
      if (!keyboardFocus) {
        failures.push({ name: 'Dictado teclado', issues: ['el foco no volvió al cuadro de texto'] });
        console.log('FAIL Dictado teclado\n     - el foco no volvió al cuadro de texto');
      } else {
        console.log('OK   Dictado teclado  foco en #meal-text');
      }

      // Grabando, confirmación segura y transcripción cancelada tardía.
      await load('dictation-slow');
      await waitH1('Hoy');
      await clickSelector('button[aria-label="Escribir comida"]');
      await waitH1('Nueva comida');
      await clickText('Dictar');
      const sawRecording = await waitFor(
        `!!document.querySelector('main .recording h2') && document.querySelector('main .recording h2').textContent.includes('Escuchando')`,
        5000,
      );
      if (!sawRecording) throw new Error('No se vio el estado Grabando');
      await waitFor(`document.activeElement && document.activeElement.tagName === 'H1'`, 2500);
      await sleep(80);
      const timeAria = await evaluate(
        `document.querySelector('main .rec-time')?.getAttribute('aria-label') || ''`,
      );
      if (!/^Tiempo grabado: 0:\d\d de 0:30$/.test(timeAria)) {
        failures.push({ name: 'Dictado contador', issues: [`aria-label inesperado: ${timeAria}`] });
        console.log(`FAIL Dictado contador\n     - aria-label inesperado: ${timeAria}`);
      } else {
        console.log(`OK   Dictado contador  "${timeAria}"`);
      }
      await check('Dictado grabando');
      await sleep(700);
      // Abre confirmación con el foco en Cancelar (como un toque real).
      await evaluate(`(() => {
        const btn = Array.from(document.querySelectorAll('main button')).find((b) => b.textContent.trim() === 'Cancelar');
        if (!btn) return false;
        btn.focus();
        btn.click();
        return true;
      })()`);
      const sawDialog = await waitFor(
        `!!document.querySelector('[role="alertdialog"]')`,
        2500,
      );
      if (!sawDialog) throw new Error('Cancelar no abrió un diálogo role=alertdialog');
      await waitFor(
        `document.activeElement && document.querySelector('[role="alertdialog"]').contains(document.activeElement)`,
        2500,
      );
      await sleep(60);
      const dialogCopy = await evaluate(
        `(() => { const d = document.querySelector('[role="alertdialog"]'); return Array.from(d.querySelectorAll('button')).map((b) => b.textContent.trim()); })()`,
      );
      if (dialogCopy[0] !== 'Seguir grabando' || dialogCopy[1] !== 'Sí, descartar grabación') {
        failures.push({ name: 'Confirmar grabación textos', issues: [`botones inesperados: ${JSON.stringify(dialogCopy)}`] });
        console.log(`FAIL Confirmar grabación textos\n     - botones inesperados: ${JSON.stringify(dialogCopy)}`);
      }
      await check('Dictado confirmar');
      // Escape = opción segura, y el foco vuelve al control que abrió.
      await evaluate(
        `document.querySelector('[role="alertdialog"]').dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))`,
      );
      const closedSafe = await waitFor(
        `!document.querySelector('[role="alertdialog"]') && !!document.querySelector('main .recording')`,
        2500,
      );
      if (!closedSafe) throw new Error('Escape no cerró el diálogo manteniendo la grabación');
      const returnedFocus = await waitFor(
        `document.activeElement && document.activeElement.textContent.trim() === 'Cancelar'`,
        2500,
      );
      if (!returnedFocus) {
        const got = await evaluate(`document.activeElement?.textContent?.trim() || document.activeElement?.tagName || ''`);
        failures.push({ name: 'Foco tras diálogo', issues: [`no volvió a Cancelar: ${got}`] });
        console.log(`FAIL Foco tras diálogo\n     - no volvió a Cancelar: ${got}`);
      } else {
        console.log('OK   Foco tras diálogo  volvió a Cancelar');
      }
      // Terminar y pasar a Transcribiendo.
      await clickText('Terminar');
      const sawTranscribing = await waitFor(
        `!!document.querySelector('main .recording h2') && document.querySelector('main .recording h2').textContent.includes('Transcribiendo')`,
        3000,
      );
      if (!sawTranscribing) throw new Error('No se vio el estado Transcribiendo');
      await waitFor(`document.activeElement && document.activeElement.tagName === 'H1'`, 2500);
      await sleep(60);
      const liveTranscribing = await evaluate(
        `document.querySelector('#live-region')?.textContent || ''`,
      );
      if (!liveTranscribing.includes('Transcribiendo, puede tardar unos segundos')) {
        failures.push({ name: 'Anuncio transcribiendo', issues: [`live: ${liveTranscribing}`] });
        console.log(`FAIL Anuncio transcribiendo\n     - live: ${liveTranscribing}`);
      }
      await check('Dictado transcribiendo');
      const sawProgressbar = await waitFor(
        `!!document.querySelector('main [role="progressbar"]')`,
        2500,
      );
      if (!sawProgressbar) throw new Error('No se vio la barra de progreso de la transcripción');
      const progressBefore = await evaluate(
        `(() => {
          const bar = document.querySelector('main [role="progressbar"]');
          const panel = document.querySelector('main .recording');
          const text = panel ? panel.textContent : '';
          const estimate = text.match(/Tarda unos (\\d+) segundos \\(el modelo preciso es más lento\\)/);
          return {
            label: bar.getAttribute('aria-label') || '',
            now: Number(bar.getAttribute('aria-valuenow')),
            min: bar.getAttribute('aria-valuemin'),
            max: bar.getAttribute('aria-valuemax'),
            valueText: bar.getAttribute('aria-valuetext') || '',
            estimateSeconds: estimate ? Number(estimate[1]) : null,
          };
        })()`,
      );
      await sleep(500);
      const progressAfter = await evaluate(
        `Number(document.querySelector('main [role="progressbar"]')?.getAttribute('aria-valuenow'))`,
      );
      const progressTextMatch = progressBefore.valueText.match(/^Transcribiendo, unos (\d+) segundos$/);
      const progressIssues = [];
      if (!progressBefore.label.trim()) progressIssues.push('falta nombre accesible');
      if (!Number.isFinite(progressBefore.now) || progressBefore.now < 0 || progressBefore.now > 95) {
        progressIssues.push(`aria-valuenow fuera de rango: ${progressBefore.now}`);
      }
      if (progressBefore.min !== '0' || progressBefore.max !== '100') {
        progressIssues.push(`min/max inesperados: ${progressBefore.min}/${progressBefore.max}`);
      }
      if (!progressTextMatch) {
        progressIssues.push(`aria-valuetext inesperado: ${progressBefore.valueText}`);
      } else if (
        progressBefore.estimateSeconds === null ||
        Number(progressTextMatch[1]) !== progressBefore.estimateSeconds
      ) {
        progressIssues.push(
          `espera estimada no coincide: texto=${progressBefore.estimateSeconds} valuetext=${progressBefore.valueText}`,
        );
      }
      if (!(Number.isFinite(progressAfter) && progressAfter > progressBefore.now && progressAfter <= 95)) {
        progressIssues.push(`el progreso no avanzó: ${progressBefore.now} -> ${progressAfter}`);
      }
      if (progressIssues.length) {
        failures.push({ name: 'Barra transcripción', issues: progressIssues });
        console.log(`FAIL Barra transcripción\n     - ${progressIssues.join('\n     - ')}`);
      } else {
        console.log(
          `OK   Barra transcripción  "${progressBefore.label}" ${progressBefore.now}% -> ${progressAfter}%  "${progressBefore.valueText}"`,
        );
      }
      await clickText('Cancelar');
      const sawCancelDialog = await waitFor(
        `!!document.querySelector('[role="alertdialog"]')`,
        2500,
      );
      if (!sawCancelDialog) throw new Error('Cancelar transcripción no abrió confirmación');
      await waitFor(
        `document.activeElement && document.querySelector('[role="alertdialog"]').contains(document.activeElement)`,
        2500,
      );
      const cancelDialogCopy = await evaluate(
        `(() => { const d = document.querySelector('[role="alertdialog"]'); return Array.from(d.querySelectorAll('button')).map((b) => b.textContent.trim()); })()`,
      );
      if (cancelDialogCopy[0] !== 'Seguir esperando' || cancelDialogCopy[1] !== 'Sí, cancelar') {
        failures.push({ name: 'Confirmar transcripción textos', issues: [`botones inesperados: ${JSON.stringify(cancelDialogCopy)}`] });
        console.log(`FAIL Confirmar transcripción textos\n     - botones inesperados: ${JSON.stringify(cancelDialogCopy)}`);
      }
      const cancelDialogBody = await evaluate(
        `document.querySelector('[role="alertdialog"]')?.textContent || ''`,
      );
      if (!cancelDialogBody.includes('Se descarta lo grabado')) {
        failures.push({ name: 'Confirmar transcripción descarta', issues: [`texto sin descarte: ${cancelDialogBody}`] });
        console.log(`FAIL Confirmar transcripción descarta\n     - texto sin descarte: ${cancelDialogBody}`);
      } else {
        console.log('OK   Confirmar transcripción descarta  menciona que se descarta lo grabado');
      }
      await clickText('Sí, cancelar');
      const cancelled = await waitFor(
        `!document.querySelector('[role="alertdialog"]') && !!document.querySelector('#meal-text')`,
        3000,
      );
      if (!cancelled) throw new Error('Cancelar transcripción no volvió al cuadro de texto');
      const cancelCalls = await evaluate(`window.__dictationCalls.cancel`);
      if (cancelCalls < 1) {
        failures.push({ name: 'Cancelar transcripción', issues: [`cancel_transcription no se llamó: ${cancelCalls}`] });
        console.log(`FAIL Cancelar transcripción\n     - cancel_transcription no se llamó: ${cancelCalls}`);
      } else {
        console.log('OK   Cancelar transcripción  cancel_transcription llamado');
      }
      // El resultado tardío no debe insertar texto tras cancelar.
      await sleep(1500);
      const lateValue = await evaluate(`document.querySelector('#meal-text')?.value || ''`);
      if (lateValue !== '') {
        failures.push({ name: 'Resultado tardío', issues: [`insertó texto tras cancelar: ${JSON.stringify(lateValue)}`] });
        console.log(`FAIL Resultado tardío\n     - insertó texto tras cancelar: ${JSON.stringify(lateValue)}`);
      } else {
        console.log('OK   Resultado tardío  ignorado tras cancelar');
      }

      // Inserción en la posición del cursor, foco vuelve al cuadro y anuncio.
      await load('dictation-ok');
      await waitH1('Hoy');
      await clickSelector('button[aria-label="Escribir comida"]');
      await waitH1('Nueva comida');
      await fill('#meal-text', 'Hoy comí');
      await evaluate(`(() => {
        const ta = document.querySelector('#meal-text');
        ta.focus();
        ta.setSelectionRange(ta.value.length, ta.value.length);
        return true;
      })()`);
      await clickText('Dictar');
      await waitFor(`document.querySelector('main .recording') !== null`, 5000);
      await sleep(700);
      await clickText('Terminar');
      await waitFor(
        `!!document.querySelector('#meal-text') && document.querySelector('#meal-text').value.includes('Arroz con pollo')`,
        4000,
      );
      const inserted = await evaluate(
        `(() => {
          const ta = document.querySelector('#meal-text');
          return { value: ta.value, cursor: ta.selectionStart, focused: document.activeElement === ta, live: document.querySelector('#live-region')?.textContent || '' };
        })()`,
      );
      if (inserted.value !== 'Hoy comí Arroz con pollo' || inserted.cursor !== inserted.value.length || !inserted.focused) {
        failures.push({ name: 'Inserción dictado', issues: [`estado inesperado: ${JSON.stringify(inserted)}`] });
        console.log(`FAIL Inserción dictado\n     - estado inesperado: ${JSON.stringify(inserted)}`);
      } else {
        console.log('OK   Inserción dictado  texto insertado con foco y cursor al final');
      }
      await waitFor(`(document.querySelector('#live-region')?.textContent || '').includes('Dictado listo, revisa el texto')`, 2000);
      const readyLive = await evaluate(`document.querySelector('#live-region')?.textContent || ''`);
      if (!readyLive.includes('Dictado listo, revisa el texto')) {
        failures.push({ name: 'Anuncio dictado listo', issues: [`live: ${readyLive}`] });
        console.log(`FAIL Anuncio dictado listo\n     - live: ${readyLive}`);
      } else {
        console.log('OK   Anuncio dictado listo  "Dictado listo, revisa el texto"');
      }
      const stillText = await evaluate(`document.querySelector('main h1')?.textContent || ''`);
      if (!stillText.includes('Nueva comida')) {
        failures.push({ name: 'Dictado no calcula solo', issues: [`h1 inesperado: ${stillText}`] });
        console.log(`FAIL Dictado no calcula solo\n     - h1 inesperado: ${stillText}`);
      } else {
        console.log('OK   Dictado no calcula solo  sigue en Nueva comida');
      }

      // Resultado vacío, solo puntuación o error de silencio -> «No se escuchó nada».
      for (const [emptyScenario, emptyName] of [
        ['dictation-punct', 'Dictado sin voz (puntuación)'],
        ['dictation-empty', 'Dictado sin voz (texto vacío)'],
        ['dictation-silence', 'Dictado sin voz (error de silencio)'],
      ]) {
        await load(emptyScenario);
        await waitH1('Hoy');
        await clickSelector('button[aria-label="Escribir comida"]');
        await waitH1('Nueva comida');
        await clickText('Dictar');
        await waitFor(`document.querySelector('main .recording') !== null`, 5000);
        await sleep(700);
        await clickText('Terminar');
        const sawNothingHeard = await waitFor(
          `!!Array.from(document.querySelectorAll('[role="alert"]')).find((e) => e.textContent.includes('No se escuchó nada. Acerca el teléfono y habla un poco más fuerte.'))`,
          5000,
        );
        if (!sawNothingHeard) throw new Error(`No se mostró el mensaje de no se escuchó nada (${emptyScenario})`);
        await waitFor(
          `(document.querySelector('#live-region')?.textContent || '').includes('No se escuchó nada. Acerca el teléfono y habla un poco más fuerte.')`,
          2500,
        );
        const emptyState = await evaluate(
          `(() => {
            const live = document.querySelector('#live-region')?.textContent || '';
            const ta = document.querySelector('#meal-text');
            const active = document.activeElement;
            return {
              live,
              focusedId: active ? active.id : '',
              focusedTag: active ? active.tagName : '',
              value: ta ? ta.value : null,
            };
          })()`,
        );
        if (emptyState.live.includes('Dictado listo, revisa el texto')) {
          failures.push({ name: emptyName, issues: [`anunció dictado listo: ${emptyState.live}`] });
          console.log(`FAIL ${emptyName}\n     - anunció dictado listo: ${emptyState.live}`);
        }
        if (emptyState.focusedTag !== 'H1' || emptyState.focusedId === 'meal-text') {
          failures.push({
            name: emptyName,
            issues: [`foco incoherente: ${emptyState.focusedTag}#${emptyState.focusedId}`],
          });
          console.log(`FAIL ${emptyName}\n     - foco incoherente: ${emptyState.focusedTag}#${emptyState.focusedId}`);
        }
        if (emptyState.value !== '') {
          failures.push({ name: emptyName, issues: [`cuadro no vacío: ${JSON.stringify(emptyState.value)}`] });
          console.log(`FAIL ${emptyName}\n     - cuadro no vacío: ${JSON.stringify(emptyState.value)}`);
        }
        await check(emptyName);
      }

      // No Android / error del backend con salida al teclado.
      await load('dictation-platform');
      await waitH1('Hoy');
      await clickSelector('button[aria-label="Escribir comida"]');
      await waitH1('Nueva comida');
      await clickText('Dictar');
      await waitFor(`document.querySelector('main .recording') !== null`, 5000);
      await sleep(700);
      await clickText('Terminar');
      const sawPlatform = await waitFor(
        `!!Array.from(document.querySelectorAll('[role="alert"]')).find((e) => e.textContent.includes('El dictado local solo está disponible en Android.'))`,
        5000,
      );
      if (!sawPlatform) throw new Error('No se mostró el error de no Android');
      await waitFor(`document.activeElement && document.activeElement.tagName === 'H1'`, 2500);
      await check('Dictado no Android');
    }

    // ---------- Modelos de voz (S19/T42) ----------
    const openVoiceFromSettings = async () => {
      await openSettings();
      const clicked = await evaluate(`(() => {
        const b = Array.from(document.querySelectorAll('main button.nav-row')).find((x) => x.textContent.includes('Dictado de voz'));
        if (!b) return false;
        b.click();
        return true;
      })()`);
      if (!clicked) throw new Error('No encontré el nav-row Dictado de voz en Ajustes');
      await waitDocTitle('Dictado de voz');
    };
    const cardButton = async (modelName, label) => {
      const ok = await evaluate(`(() => {
        const cards = Array.from(document.querySelectorAll('.model-card'));
        const card = cards.find((c) => (c.querySelector('h2')?.textContent || '').includes(${JSON.stringify(modelName)}));
        if (!card) return false;
        const btn = Array.from(card.querySelectorAll('button')).find((b) =>
          (b.innerText || '').replace(/\\s+/g, ' ').trim() === ${JSON.stringify(label)} ||
          (b.getAttribute('aria-label') || '') === ${JSON.stringify(label)});
        if (!btn) return false;
        btn.click();
        return true;
      })()`);
      if (!ok) throw new Error(`No encontré botón ${label} en la tarjeta ${modelName}`);
    };
    const clickDialogButton = async (label) => {
      const ok = await evaluate(`(() => {
        const d = document.querySelector('[role="alertdialog"]');
        if (!d) return false;
        const b = Array.from(d.querySelectorAll('button')).find((x) => (x.innerText || '').trim() === ${JSON.stringify(label)});
        if (!b) return false;
        b.click();
        return true;
      })()`);
      if (!ok) throw new Error(`No encontré botón ${label} en el diálogo`);
    };
    const dialogButtons = async () =>
      evaluate(`(() => {
        const d = document.querySelector('[role="alertdialog"]');
        if (!d) return null;
        return {
          body: d.textContent.replace(/\\s+/g, ' ').trim(),
          buttons: Array.from(d.querySelectorAll('button')).map((b) => b.textContent.trim()),
          focusedInside: !!document.activeElement && d.contains(document.activeElement),
        };
      })()`);

    await load('voz-list');
    await waitH1('Hoy');
    await openSettings();
    const voiceNav = await evaluate(`(() => {
      const rows = Array.from(document.querySelectorAll('main button.nav-row'));
      const voiceIndex = rows.findIndex((r) => r.textContent.includes('Dictado de voz'));
      const dataIndex = rows.findIndex((r) => r.textContent.includes('Tus datos'));
      return { voiceIndex, dataIndex, text: voiceIndex >= 0 ? rows[voiceIndex].textContent.replace(/\\s+/g, ' ').trim() : '' };
    })()`);
    if (voiceNav.voiceIndex < 0 || voiceNav.dataIndex < 0 || voiceNav.voiceIndex >= voiceNav.dataIndex) {
      failures.push({ name: 'Ajustes fila Dictado de voz', issues: [JSON.stringify(voiceNav)] });
      console.log(`FAIL Ajustes fila Dictado de voz\n     - ${JSON.stringify(voiceNav)}`);
    } else {
      console.log(`OK   Ajustes fila Dictado de voz  "${voiceNav.text}" antes de Tus datos`);
    }
    await check('Ajustes con Dictado de voz');
    await evaluate(`(() => {
      const b = Array.from(document.querySelectorAll('main button.nav-row')).find((x) => x.textContent.includes('Dictado de voz'));
      b.click(); return true;
    })()`);
    await waitDocTitle('Dictado de voz');
    await waitFor(`document.querySelectorAll('.model-card').length === 4`, 3000);
    await check('Dictado de voz');
    const voiceList = await evaluate(`(() => {
      const cards = Array.from(document.querySelectorAll('.model-card')).map((c) => ({
        name: c.querySelector('h2')?.textContent || '',
        classes: c.className,
        text: c.textContent.replace(/\\s+/g, ' ').trim(),
        progress: (() => {
          const bar = c.querySelector('[role="progressbar"]');
          if (!bar) return null;
          return {
            label: bar.getAttribute('aria-label'),
            now: bar.getAttribute('aria-valuenow'),
            min: bar.getAttribute('aria-valuemin'),
            max: bar.getAttribute('aria-valuemax'),
            labelStatus: c.querySelector('.model-state')?.textContent.replace(/\\s+/g, ' ').trim() || '',
          };
        })(),
        downloadDisabled: (() => {
          const b = Array.from(c.querySelectorAll('button')).find((x) => x.textContent.includes('Descargar'));
          return b ? b.disabled : null;
        })(),
        buttons: Array.from(c.querySelectorAll('button')).map((b) => b.textContent.replace(/\\s+/g, ' ').trim()),
      }));
      return {
        cards,
        busyHelp: Array.from(document.querySelectorAll('main p.help')).some((p) => p.textContent.includes('Hay otra descarga en curso')),
      };
    })()`);
    const voiceListIssues = [];
    const names = voiceList.cards.map((c) => c.name);
    if (JSON.stringify(names) !== JSON.stringify(['Moonshine español', 'Whisper small', 'Whisper tiny', 'Parakeet v3'])) {
      voiceListIssues.push(`orden/nombres inesperados: ${JSON.stringify(names)}`);
    }
    const selectedCard = voiceList.cards[0];
    if (!selectedCard.classes.includes('selected') || !selectedCard.text.includes('En uso') || !selectedCard.buttons.includes('Probar este modelo') || !selectedCard.buttons.includes('Borrar')) {
      voiceListIssues.push(`tarjeta en uso inesperada: ${JSON.stringify(selectedCard)}`);
    }
    const downloadingCard = voiceList.cards[1];
    if (!downloadingCard.progress || downloadingCard.progress.now !== '42' || downloadingCard.progress.min !== '0' || downloadingCard.progress.max !== '100' || downloadingCard.progress.label !== 'Descargando Whisper small' || downloadingCard.progress.labelStatus !== 'Descargando… 42 % · 268 de 639 MB' || !downloadingCard.buttons.includes('Cancelar descarga')) {
      voiceListIssues.push(`tarjeta descargando inesperada: ${JSON.stringify(downloadingCard)}`);
    }
    const installedCard = voiceList.cards[2];
    if (!installedCard.text.includes('Listo') || !installedCard.buttons.includes('Usar este modelo') || !installedCard.buttons.includes('Probar este modelo') || !installedCard.buttons.includes('Borrar') || installedCard.classes.includes('selected')) {
      voiceListIssues.push(`tarjeta instalada sin elegir inesperada: ${JSON.stringify(installedCard)}`);
    }
    const missingCard = voiceList.cards[3];
    if (!missingCard.text.includes('Experimental') || !missingCard.buttons.includes('Descargar') || missingCard.downloadDisabled !== true || !voiceList.busyHelp) {
      voiceListIssues.push(`tarjeta no instalada inesperada: ${JSON.stringify(missingCard)} help=${voiceList.busyHelp}`);
    }
    if (voiceListIssues.length) {
      failures.push({ name: 'Dictado de voz estados', issues: voiceListIssues });
      console.log(`FAIL Dictado de voz estados\n     - ${voiceListIssues.join('\n     - ')}`);
    } else {
      console.log('OK   Dictado de voz estados  recomendado primero, en uso, descargando 42 %, listo y experimental deshabilitado con explicación');
    }

    // Confirmación al cancelar descarga: Escape = seguir descargando.
    await cardButton('Whisper small', 'Cancelar descarga');
    await waitFor(`!!document.querySelector('[role="alertdialog"]')`, 2500);
    await waitFor(`document.activeElement && document.querySelector('[role="alertdialog"]').contains(document.activeElement)`, 2500);
    await sleep(80);
    await check('Confirmar cancelar descarga');
    const cancelCopy = await dialogButtons();
    if (!cancelCopy || !cancelCopy.body.includes('¿Cancelar la descarga?') || !cancelCopy.body.includes('Ya bajaste 268 MB de Whisper small. Si cancelas, esa descarga se pierde.') || JSON.stringify(cancelCopy.buttons) !== JSON.stringify(['Seguir descargando', 'Sí, cancelar']) || !cancelCopy.focusedInside) {
      failures.push({ name: 'Diálogo cancelar descarga', issues: [JSON.stringify(cancelCopy)] });
      console.log(`FAIL Diálogo cancelar descarga\n     - ${JSON.stringify(cancelCopy)}`);
    } else {
      console.log('OK   Diálogo cancelar descarga  opción segura enfocada y textos exactos');
    }
    await evaluate(`document.querySelector('[role="alertdialog"]').dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))`);
    const cancelSafe = await waitFor(`!document.querySelector('[role="alertdialog"]') && Array.from(document.querySelectorAll('.model-card')).some((c) => c.textContent.includes('Descargando… 42 %'))`, 2500);
    if (!cancelSafe) throw new Error('Escape no conservó la descarga');
    await cardButton('Whisper small', 'Cancelar descarga');
    await waitFor(`!!document.querySelector('[role="alertdialog"]')`, 2500);
    await clickDialogButton('Sí, cancelar');
    const cancelled = await waitFor(`(() => {
      const card = Array.from(document.querySelectorAll('.model-card')).find((c) => c.textContent.includes('Whisper small'));
      return !!card && !card.querySelector('[role="progressbar"]') && Array.from(card.querySelectorAll('button')).some((b) => b.textContent.trim() === 'Descargar');
    })()`, 3000);
    if (!cancelled) throw new Error('Sí, cancelar no detuvo la descarga');

    // Descarga real simulada: eventos stt-model-progress actualizan la barra y luego queda instalado.
    await cardButton('Parakeet v3', 'Descargar');
    const sawDownloadProgress = await waitFor(`(() => {
      const card = Array.from(document.querySelectorAll('.model-card')).find((c) => c.textContent.includes('Parakeet v3'));
      const bar = card && card.querySelector('[role="progressbar"]');
      return !!bar && bar.getAttribute('aria-label') === 'Descargando Parakeet v3' && /^Descargando… \\d+ %/.test(card.querySelector('.model-state')?.textContent || '');
    })()`, 4000);
    if (!sawDownloadProgress) throw new Error('No se vio la barra de progreso de la descarga simulada');
    await check('Dictado de voz descargando');
    const downloaded = await waitFor(`(() => {
      const card = Array.from(document.querySelectorAll('.model-card')).find((c) => c.textContent.includes('Parakeet v3'));
      return !!card && Array.from(card.querySelectorAll('button')).some((b) => b.textContent.trim() === 'Usar este modelo');
    })()`, 5000);
    if (!downloaded) throw new Error('La descarga simulada no terminó instalada');
    await cardButton('Parakeet v3', 'Usar este modelo');
    const selectedParakeet = await waitFor(`(() => {
      const card = Array.from(document.querySelectorAll('.model-card')).find((c) => c.textContent.includes('Parakeet v3'));
      return !!card && card.classList.contains('selected') && card.textContent.includes('En uso');
    })()`, 3000);
    if (!selectedParakeet) throw new Error('Usar este modelo no marcó la tarjeta como en uso');

    // Confirmación al borrar: Conservar el modelo mantiene la tarjeta.
    await cardButton('Moonshine español', 'Borrar');
    await waitFor(`!!document.querySelector('[role="alertdialog"]')`, 2500);
    await waitFor(`document.activeElement && document.querySelector('[role="alertdialog"]').contains(document.activeElement)`, 2500);
    await sleep(80);
    await check('Confirmar borrar modelo');
    const deleteCopy = await dialogButtons();
    if (!deleteCopy || !deleteCopy.body.includes('¿Borrar Moonshine español?') || !deleteCopy.body.includes('Se liberan 51 MB. Si quieres dictar de nuevo tendrás que descargarlo otra vez.') || JSON.stringify(deleteCopy.buttons) !== JSON.stringify(['Conservar el modelo', 'Sí, borrar']) || !deleteCopy.focusedInside) {
      failures.push({ name: 'Diálogo borrar modelo', issues: [JSON.stringify(deleteCopy)] });
      console.log(`FAIL Diálogo borrar modelo\n     - ${JSON.stringify(deleteCopy)}`);
    } else {
      console.log('OK   Diálogo borrar modelo  opción segura enfocada y textos exactos');
    }
    await clickDialogButton('Conservar el modelo');
    await waitFor(`!document.querySelector('[role="alertdialog"]')`, 2500);
    const stillThere = await evaluate(`Array.from(document.querySelectorAll('.model-card')).some((c) => c.textContent.includes('Moonshine español'))`);
    if (!stillThere) throw new Error('Conservar el modelo borró la tarjeta');
    await cardButton('Moonshine español', 'Borrar');
    await waitFor(`!!document.querySelector('[role="alertdialog"]')`, 2500);
    await clickDialogButton('Sí, borrar');
    const deleted = await waitFor(`!Array.from(document.querySelectorAll('.model-card')).some((c) => c.textContent.includes('Moonshine español'))`, 3000);
    if (!deleted) throw new Error('Sí, borrar no eliminó el modelo');

    // ---------- Probar modelo (voz-prueba): graba, prueba y muestra texto y tiempos ----------
    await load('voz-prueba');
    await waitH1('Hoy');
    await openVoiceFromSettings();
    await waitFor(`document.querySelectorAll('.model-card').length === 1`, 3000);
    await clickText('Probar este modelo');
    await waitH1('Probar Moonshine español');
    await check('Probar modelo');
    await clickText('Grabar prueba');
    const sawTestRecording = await waitFor(
      `!!document.querySelector('main .recording h2') && document.querySelector('main .recording h2').textContent.includes('Escuchando')`,
      5000,
    );
    if (!sawTestRecording) throw new Error('No se vio la grabación de la prueba');
    await sleep(900);
    await clickText('Terminar');
    const sawTestResult = await waitFor(
      `!!document.querySelector('main .test-result') && (document.querySelector('main .test-result')?.textContent || '').includes('Me comí dos huevos revueltos con una arepa y un café con leche.')`,
      6000,
    );
    if (!sawTestResult) throw new Error('No se mostró el resultado de la prueba');
    await waitFor(`document.activeElement && document.activeElement.tagName === 'H1'`, 2500);
    await sleep(80);
    await check('Probar modelo resultado');
    const testInfo = await evaluate(`(() => {
      const stats = Array.from(document.querySelectorAll('main .test-stats div')).map((d) => ({
        dt: d.querySelector('dt')?.textContent || '',
        dd: d.querySelector('dd')?.textContent || '',
      }));
      return {
        label: document.querySelector('main .test-result .label')?.textContent || '',
        text: document.querySelector('main .test-text')?.textContent || '',
        stats,
        retry: !!Array.from(document.querySelectorAll('main .dock button')).find((b) => b.textContent.includes('Grabar otra prueba')),
        testCalls: window.__sttTestCalls || 0,
      };
    })()`);
    const testIssues = [];
    const statMap = Object.fromEntries(testInfo.stats.map((s) => [s.dt, s.dd]));
    if (testInfo.label !== 'Entendió' || testInfo.text !== 'Me comí dos huevos revueltos con una arepa y un café con leche.' || statMap['Audio'] !== '4,1 s' || statMap['Cargar modelo'] !== '1,8 s' || statMap['Transcribir'] !== '2,3 s' || !testInfo.retry) {
      testIssues.push(`resultado inesperado: ${JSON.stringify(testInfo)}`);
    }
    if (testIssues.length) {
      failures.push({ name: 'Probar modelo resultado', issues: testIssues });
      console.log(`FAIL Probar modelo resultado\n     - ${testIssues.join('\n     - ')}`);
    } else {
      console.log('OK   Probar modelo resultado  texto y tiempos 4,1/1,8/2,3 s');
    }

    // ---------- S25: ajuste de investigación web apagado ----------
    await load('research-off');
    await waitH1('Hoy');
    await openSettings();
    await check('Ajustes investigación web apagada');
    const webResearchOff = await evaluate(
      `document.querySelector('button[role="switch"][aria-labelledby="web-research-sw-l"]')?.getAttribute('aria-checked')`,
    );
    if (webResearchOff !== 'false') {
      failures.push({ name: 'Investigar en la web apagado', issues: [`aria-checked=${webResearchOff}`] });
      console.log(`FAIL Investigar en la web apagado\n     - aria-checked=${webResearchOff}`);
    } else {
      console.log('OK   Investigar en la web apagado  desactivado');
    }
    await clickSelector('button[aria-label="Volver"]');
    await waitH1('Hoy');

    // ---------- S24: ajuste adaptativo apagado ----------
    await load('adaptive-off');
    await waitH1('Hoy');
    await openSettings();
    await check('Ajustes adaptativo apagado');
    const adaptiveOff = await evaluate(
      `document.querySelector('button[role="switch"][aria-labelledby="adaptive-sw-l"]')?.getAttribute('aria-checked')`,
    );
    if (adaptiveOff !== 'false') {
      failures.push({ name: 'Ajuste adaptativo apagado', issues: [`aria-checked=${adaptiveOff}`] });
      console.log(`FAIL Ajuste adaptativo apagado\n     - aria-checked=${adaptiveOff}`);
    } else {
      console.log('OK   Ajuste adaptativo apagado  desactivado');
    }
    await clickText('Editar mi plan');
    await waitH1('Mi plan');
    await check('Mi plan sin gasto observado');
    const noObserved = await evaluate(
      `!(document.querySelector('main')?.textContent || '').includes('Gasto observado')`,
    );
    if (!noObserved) {
      failures.push({ name: 'Mi plan oculta gasto observado', issues: ['aparece «Gasto observado» con el ajuste apagado'] });
      console.log('FAIL Mi plan oculta gasto observado\n     - aparece la línea');
    } else {
      console.log('OK   Mi plan oculta gasto observado  sin línea cuando está apagado');
    }

    // ---------- Otros variantes de Hoy y actualización ----------
    for (const [scenario, name] of [
      ['vacio', 'Hoy vacío'],
      ['primera', 'Hoy primera vez'],
      ['sin-plan', 'Hoy sin plan'],
      ['excedido', 'Hoy excedido'],
      ['update', 'Hoy con actualización'],
    ]) {
      await load(scenario);
      await waitH1('Hoy');
      await check(name);
    }
    await load('update');
    await waitH1('Hoy');
    const updateNotes = await evaluate(`(() => {
      const p = document.querySelector('main .update-card p');
      return {
        text: p?.textContent || '',
        whiteSpace: p ? getComputedStyle(p).whiteSpace : '',
        injected: p ? p.querySelectorAll('img, script, b').length : -1,
      };
    })()`);
    const updateNoteIssues = [];
    if (updateNotes.text !== 'Nuevo: Widget con racha semanal.\nMejoras: Registro más rápido.\nArreglos: Fecha de medición corregida.\n12 MB.') {
      updateNoteIssues.push(`texto de novedades inesperado: ${JSON.stringify(updateNotes.text)}`);
    }
    if (updateNotes.whiteSpace !== 'pre-line') {
      updateNoteIssues.push(`white-space inesperado: ${updateNotes.whiteSpace}`);
    }
    if (updateNotes.injected !== 0) {
      updateNoteIssues.push(`novedades inyectaron HTML: ${updateNotes.injected}`);
    }
    if (updateNoteIssues.length) {
      failures.push({ name: 'Actualización novedades multilínea', issues: updateNoteIssues });
      console.log(`FAIL Actualización novedades multilínea\n     - ${updateNoteIssues.join('\n     - ')}`);
    } else {
      console.log('OK   Actualización novedades multilínea  3 líneas, tamaño en línea propia y white-space pre-line');
    }
    await openSettings();
    await check('Ajustes con actualización');

    // ---------- Rutina guardas y vacía ----------
    for (const [scenario, name] of [
      ['rutina-nokey', 'Rutina sin clave'],
      ['rutina-noplan', 'Rutina sin plan'],
      ['rutina-empty', 'Rutina vacía'],
    ]) {
      await load(scenario);
      await waitH1('Hoy');
      await clickSelector('button[aria-label="Rutina"]');
      await waitDocTitle('Rutina');
      await waitFor(`document.querySelector('main h1') !== null`, 3000);
      await waitFor(`document.activeElement && document.activeElement.tagName === 'H1'`, 2000);
      await check(name);
    }


    // ---------- S16/S17: navegación con historial, atrás y confirmaciones ----------
    await load('default');
    await waitH1('Hoy');
    await clickSelector('.line');
    await waitDocTitle('Detalle de la comida');
    // Atrás real del navegador/Android vuelve a la pantalla anterior con foco y título.
    await browserBack();
    await waitDocTitle('Hoy');
    await waitH1('Hoy');
    await check('Atrás de historial a Hoy');
    const noDialogAfterBack = await evaluate(`!document.querySelector('[role="alertdialog"]')`);
    if (!noDialogAfterBack) throw new Error('Atrás desde solo lectura abrió un diálogo');

    // popstate desconocido o manipulado cae a Hoy.
    await clickSelector('.line');
    await waitDocTitle('Detalle de la comida');
    await evaluate(
      `history.replaceState('hoy|desconocido', ''); window.dispatchEvent(new PopStateEvent('popstate', { state: 'hoy|desconocido' })); true`,
    );
    await waitDocTitle('Hoy');
    await waitH1('Hoy');
    await check('popstate manipulado cae a Hoy');

    // Ajustes con cambios: atrás pide confirmar; atrás con el diálogo abierto elige la opción segura.
    await openSettings();
    await fill('#key', 'otra-clave');
    await browserBack();
    await expectDialog(
      'Ajustes atrás sin guardar',
      '¿Salir sin guardar los ajustes?',
      'Seguir aquí',
      'Sí, descartar',
    );
    await browserBack();
    await waitFor(`!document.querySelector('[role="alertdialog"]')`, 2000);
    await sleep(80);
    await waitH1('Ajustes');
    await check('Atrás con diálogo abierto');
    await browserBack();
    await expectDialog(
      'Ajustes descartar cambios',
      '¿Salir sin guardar los ajustes?',
      'Seguir aquí',
      'Sí, descartar',
    );
    await clickText('Sí, descartar');
    await waitH1('Hoy');
    await check('Ajustes descartados vuelve a Hoy');

    // Revisa y guarda: X pide confirmar y descartar reinicia a Hoy.
    await load('analyze-ok');
    await waitH1('Hoy');
    await clickSelector('button[aria-label="Escribir comida"]');
    await waitH1('Nueva comida');
    await fill('#meal-text', 'Una manzana');
    await clickText('Estimar comida');
    await waitH1('Revisa y guarda', 7000);
    await clickSelector('button[aria-label="Descartar comida"]');
    await expectDialog(
      'Revisar descartar',
      '¿Descartar esta comida?',
      'Seguir aquí',
      'Sí, descartar',
    );
    await clickText('Seguir aquí');
    await waitFor(`!document.querySelector('[role="alertdialog"]')`, 2000);
    await sleep(60);
    await waitH1('Revisa y guarda');
    await browserBack();
    await expectDialog(
      'Revisar atrás pregunta',
      '¿Descartar esta comida?',
      'Seguir aquí',
      'Sí, descartar',
    );
    await clickText('Sí, descartar');
    await waitH1('Hoy');
    await check('Revisar descartado vuelve a Hoy');

    // Cancelar análisis de texto y de foto en curso.
    await load('analyze-slow');
    await waitH1('Hoy');
    await clickSelector('button[aria-label="Escribir comida"]');
    await waitH1('Nueva comida');
    await fill('#meal-text', 'Arroz con pollo');
    await clickText('Estimar comida');
    await waitFor(`!!Array.from(document.querySelectorAll('main h2')).find((h) => h.textContent.includes('Identificando'))`, 1500);
    await clickSelector('button[aria-label="Cancelar"]');
    await expectDialog(
      'Cancelar análisis texto',
      '¿Cancelar el análisis?',
      'Seguir analizando',
      'Sí, cancelar',
    );
    await clickText('Sí, cancelar');
    await waitH1('Nueva comida');
    await waitFor(`!!document.querySelector('#meal-text')`, 2000);

    await load('analyze-slow');
    await waitH1('Hoy');
    await setFile('input[aria-label="Elegir foto de la galería"]');
    await waitFor(`!!Array.from(document.querySelectorAll('main h2')).find((h) => h.textContent.includes('Identificando'))`, 2000);
    await clickSelector('button[aria-label="Cancelar"]');
    await expectDialog(
      'Cancelar análisis foto',
      '¿Cancelar el análisis?',
      'Seguir analizando',
      'Sí, cancelar',
    );
    await clickText('Sí, cancelar');
    await waitH1('Hoy');

    // Cancelar búsqueda de producto y lectura de etiqueta.
    await load('lookup-slow');
    await waitH1('Hoy');
    await openTodayBarcode();
    await goManualCodeAndSearch('7702004003508');
    await waitFor(`document.querySelector('main h1')?.textContent.includes('Buscando producto')`, 1500);
    await clickSelector('button[aria-label="Cancelar"]');
    await expectDialog(
      'Cancelar búsqueda',
      '¿Cancelar la búsqueda?',
      'Seguir buscando',
      'Sí, cancelar',
    );
    await clickText('Sí, cancelar');
    await waitH1('Número del código');

    await load('label-slow');
    await waitH1('Hoy');
    await openTodayBarcode();
    await goManualCodeAndSearch('7702004003508');
    await waitDocTitle('Producto', 6000);
    await setFile('input[aria-label="Elegir foto de la etiqueta nutricional"]');
    await waitH1('Leyendo etiqueta', 5000);
    await clickSelector('button[aria-label="Cancelar"]');
    await expectDialog(
      'Cancelar lectura etiqueta',
      '¿Cancelar la lectura?',
      'Seguir leyendo',
      'Sí, cancelar',
    );
    await clickText('Sí, cancelar');
    await waitDocTitle('Producto', 3000);

    // Producto manual con datos escritos.
    await load('product-missing');
    await waitH1('Hoy');
    await openTodayBarcode();
    await goManualCodeAndSearch('7702004003508');
    await waitDocTitle('Producto', 6000);
    await clickText('Escribir');
    await waitH1('Datos del producto', 5000);
    await fill('#pn', 'Galleta casera');
    await clickText('Volver');
    await expectDialog(
      'Manual sin guardar',
      '¿Descartar este producto?',
      'Seguir aquí',
      'Sí, descartar',
    );
    await clickText('Sí, descartar');
    await waitDocTitle('Producto', 3000);

    // Borrar un producto guardado: diálogo en vez del doble toque.
    await load('product-custom');
    await waitH1('Hoy');
    await openTodayBarcode();
    await goManualCodeAndSearch('7702004003508');
    await waitDocTitle('Producto', 6000);
    await clickText('Corregir datos');
    await waitH1('Datos del producto', 5000);
    const deleteProductLabel = await evaluate(
      `Array.from(document.querySelectorAll('main button')).find((b) => b.textContent.includes('Toca otra vez')) ? 'toca-otra-vez' : 'ok'`,
    );
    if (deleteProductLabel !== 'ok') throw new Error('Sigue apareciendo «Toca otra vez para borrar»');
    await clickText('Borrar producto guardado');
    await expectDialog(
      'Borrar producto guardado',
      '¿Borrar este producto?',
      'Seguir aquí',
      'Sí, borrar',
    );
    await clickText('Sí, borrar');
    await waitH1('Escanear código', 4000);

    // Plan y medición con cambios sin guardar.
    await load('default');
    await waitH1('Hoy');
    await openSettings();
    await clickText('Editar mi plan');
    await waitH1('Mi plan');
    await fill('#height', '170');
    await clickText('Volver a Ajustes');
    await expectDialog(
      'Plan sin guardar',
      '¿Salir sin guardar tu plan?',
      'Seguir aquí',
      'Sí, descartar',
    );
    await clickText('Sí, descartar');
    await waitH1('Ajustes');
    await clickText('Ver progreso');
    await waitH1('Progreso');
    await fill('#m-weight', '79');
    await clickText('Volver a Ajustes');
    await expectDialog(
      'Medición sin guardar',
      '¿Salir sin guardar la medición?',
      'Seguir aquí',
      'Sí, descartar',
    );
    await clickText('Sí, descartar');
    await waitH1('Ajustes');
    // Solo lectura: Progreso sin cambios vuelve directo.
    await clickText('Ver progreso');
    await waitH1('Progreso');
    await clickText('Volver a Ajustes');
    await waitH1('Ajustes');
    if (await evaluate(`!!document.querySelector('[role="alertdialog"]')`)) {
      throw new Error('Volver de Progreso sin cambios abrió confirmación');
    }

    // Borrar una comida pide confirmar.
    await load('default');
    await waitH1('Hoy');
    await clickSelector('.line');
    await waitDocTitle('Detalle de la comida');
    await clickText('Borrar esta comida');
    await expectDialog(
      'Borrar comida',
      '¿Borrar esta comida?',
      'Seguir aquí',
      'Sí, borrar',
    );
    await clickText('Seguir aquí');
    await waitFor(`!document.querySelector('[role="alertdialog"]')`, 2000);
    await sleep(60);
    await clickText('Borrar esta comida');
    await expectDialog(
      'Borrar comida confirmado',
      '¿Borrar esta comida?',
      'Seguir aquí',
      'Sí, borrar',
    );
    await clickText('Sí, borrar');
    await waitH1('Hoy');

    // Borrador de rutina: atrás pide confirmar.
    await load('default');
    await waitH1('Hoy');
    await clickSelector('button[aria-label="Rutina"]');
    await waitDocTitle('Rutina');
    await clickText('Actualizar rutina');
    await waitFor(`document.querySelector('main h1')?.textContent.includes('Rutina nueva de prueba')`, 5000);
    await clickSelector('button[aria-label="Volver a la rutina actual"]');
    await expectDialog(
      'Rutina borrador atrás',
      '¿Descartar la rutina nueva?',
      'Seguir aquí',
      'Sí, descartar',
    );
    await clickText('Sí, descartar');
    await waitH1('Hoy');

    // Cancelar generación de rutina en curso.
    await load('routine-slow');
    await waitH1('Hoy');
    await clickSelector('button[aria-label="Rutina"]');
    await waitDocTitle('Rutina');
    await clickText('Actualizar rutina');
    await waitFor(`Array.from(document.querySelectorAll('main .dock button')).some((b) => b.textContent.trim() === 'Cancelar')`, 2000);
    await clickText('Cancelar');
    await expectDialog(
      'Cancelar generación rutina',
      '¿Cancelar la generación?',
      'Seguir esperando',
      'Sí, cancelar',
    );
    await clickText('Sí, cancelar');
    await waitFor(`!Array.from(document.querySelectorAll('main .dock button')).some((b) => b.textContent.trim() === 'Cancelar')`, 2000);
    await waitFor(`document.querySelector('main h1')?.textContent.includes('Full body en casa')`, 2000);

    // Cancelar descarga de actualización: diálogo, atrás con diálogo seguro, y confirmar.
    await load('update-slow');
    await waitH1('Hoy');
    await clickText('Actualizar');
    await waitFor(`Array.from(document.querySelectorAll('main button')).some((b) => b.textContent.trim() === 'Cancelar descarga')`, 2000);
    await clickText('Cancelar descarga');
    await expectDialog(
      'Cancelar descarga actualización',
      '¿Cancelar la descarga?',
      'Seguir descargando',
      'Sí, cancelar',
    );
    await browserBack();
    await waitFor(`!document.querySelector('[role="alertdialog"]')`, 2000);
    await waitH1('Hoy');
    await check('Diálogo en Hoy con atrás seguro');
    await clickText('Cancelar descarga');
    await expectDialog(
      'Cancelar descarga confirmado',
      '¿Cancelar la descarga?',
      'Seguir descargando',
      'Sí, cancelar',
    );
    await clickText('Sí, cancelar');
    await waitFor(
      `Array.from(document.querySelectorAll('main p')).some((p) => p.textContent.includes('Descarga cancelada.'))`,
      2500,
    );
    await check('Actualización cancelada');

    // ---------- S30: rutina con 6 días, imágenes reales grandes y emulación móvil ----------
    for (const metrics of [
      { width: 411, height: 900, deviceScaleFactor: 2.25 },
      { width: 360, height: 800, deviceScaleFactor: 3 },
    ]) {
      const name = `S30 Rutina móvil ${metrics.width}px${rootFont ? ' fuente ' + rootFont : ''}`;
      const issues = [];
      await cdp.send('Emulation.setDeviceMetricsOverride', { ...metrics, mobile: true });
      await load('rutina-mobile-ancha');
      await waitH1('Hoy');
      await clickSelector('button[aria-label="Rutina"]');
      await waitDocTitle('Rutina');
      await waitFor(`document.querySelector('main h1')?.textContent.includes('Full body en casa')`, 5000);
      await clickSelector('#routine-tab-1');
      await sleep(80);
      await clickSelector('#routine-tab-0');
      const imagesOk = await waitFor(
        `(() => {
          const imgs = Array.from(document.querySelectorAll('main .xframe img'));
          return imgs.length >= 4 && imgs.every((i) => i.complete && i.naturalWidth >= 1200 && i.naturalHeight >= 900);
        })()`,
        10000,
      );
      if (!imagesOk) {
        const info = await evaluate(`(() => {
          const imgs = Array.from(document.querySelectorAll('main .xframe img'));
          return { count: imgs.length, sizes: imgs.map((i) => [i.complete, i.naturalWidth, i.naturalHeight]) };
        })()`);
        issues.push(`imágenes grandes no cargaron: ${JSON.stringify(info)}`);
      }
      const layout = await evaluate(`(() => {
        const doc = document.documentElement;
        const vw = doc.clientWidth || window.innerWidth;
        const clips = (el) => {
          let p = el.parentElement;
          while (p && p !== doc) {
            const ox = getComputedStyle(p).overflowX;
            if (ox === 'auto' || ox === 'scroll' || ox === 'hidden' || ox === 'clip') return true;
            p = p.parentElement;
          }
          return false;
        };
        const offenders = [];
        for (const el of document.querySelectorAll('body *')) {
          const r = el.getBoundingClientRect();
          if (r.width <= 0 || r.height <= 0) continue;
          if (r.right <= vw + 1) continue;
          if (clips(el)) continue;
          const cls = typeof el.className === 'string' ? el.className : '';
          offenders.push({
            tag: el.tagName.toLowerCase(),
            cls: cls.slice(0, 60),
            text: (el.textContent || '').replace(/\\s+/g, ' ').trim().slice(0, 50),
            right: Math.round(r.right),
            width: Math.round(r.width),
          });
        }
        offenders.sort((a, b) => b.right - a.right);
        const firstChips = document.querySelector('main .xcard .setchips');
        const firstLoad = document.querySelector('main .xcard .load');
        const cr = firstChips ? firstChips.getBoundingClientRect() : null;
        const lr = firstLoad ? firstLoad.getBoundingClientRect() : null;
        return {
          innerWidth: window.innerWidth,
          clientWidth: vw,
          scrollWidth: doc.scrollWidth,
          scale: window.visualViewport ? window.visualViewport.scale : 1,
          offenders: offenders.slice(0, 10),
          offenderCount: offenders.length,
          tabs: document.querySelectorAll('.day-tabs button').length,
          cards: document.querySelectorAll('main .xtrack .xcard').length,
          chipsLoadSameRow: cr && lr ? lr.top < cr.bottom && lr.bottom > cr.top : null,
        };
      })()`);
      if (layout.scrollWidth > layout.innerWidth) {
        issues.push(`desborde horizontal: scrollWidth=${layout.scrollWidth} innerWidth=${layout.innerWidth} (${(layout.scrollWidth / layout.innerWidth).toFixed(2)}x)`);
      }
      if (layout.scrollWidth > layout.clientWidth) {
        issues.push(`desborde horizontal del viewport: scrollWidth=${layout.scrollWidth} clientWidth=${layout.clientWidth} (${(layout.scrollWidth / layout.clientWidth).toFixed(2)}x)`);
      }
      if (layout.scale !== 1) issues.push(`visualViewport.scale=${layout.scale}`);
      if (layout.offenderCount > 0) {
        issues.push(
          `elementos fuera del viewport (${layout.offenderCount}): ` +
            layout.offenders
              .map((o) => `<${o.tag} class="${o.cls}"> right=${o.right} width=${o.width} "${o.text}"`)
              .join('; '),
        );
      }
      if (layout.tabs !== 6) issues.push(`pestañas de día=${layout.tabs} (esperaba 6)`);
      if (layout.cards < 6) issues.push(`tarjetas del día=${layout.cards} (esperaba 6+)`);
      if (!rootFont && metrics.width === 411 && layout.chipsLoadSameRow === false) {
        issues.push('el campo de kg quedó en otra fila que las marcas de series');
      }
      visited.push(name);
      if (issues.length) {
        failures.push({ name, issues });
        console.log(`FAIL ${name}`);
        for (const issue of issues) console.log(`     - ${issue}`);
      } else {
        console.log(`OK   ${name}  scrollWidth=${layout.scrollWidth} innerWidth=${layout.innerWidth} clientWidth=${layout.clientWidth} scale=${layout.scale}`);
      }
    }

    // ---------- Rutina: duración personalizada ----------
    {
      await cdp.send('Emulation.setDeviceMetricsOverride', { width: 360, height: 800, deviceScaleFactor: 2, mobile: true });
      const issues = [];
      const overflow = async () => evaluate(`(() => {
        const doc = document.documentElement;
        return {
          scrollWidth: doc.scrollWidth,
          innerWidth: window.innerWidth,
          clientWidth: doc.clientWidth || window.innerWidth,
          minimal: doc.querySelectorAll('.seg-stack button[role="radio"]').length,
        };
      })()`);
      await load('rutina-90');
      await waitH1('Hoy');
      await clickSelector('button[aria-label="Rutina"]');
      await waitDocTitle('Rutina');
      await waitFor(`document.querySelector('main h1')?.textContent.includes('Full body en casa')`, 5000);
      const saved = await evaluate(`(() => {
        const buttons = Array.from(document.querySelectorAll('.seg-stack button[role="radio"]'));
        const custom = buttons.find((b) => b.textContent.trim() === 'Otra duración');
        const presets = buttons.filter((b) => b !== custom);
        const input = document.getElementById('r-custom-minutes');
        return {
          customChecked: custom?.getAttribute('aria-checked'),
          presetChecked: presets.some((b) => b.getAttribute('aria-checked') === 'true'),
          inputValue: input?.value,
          inputMode: input?.getAttribute('inputmode'),
          label: document.querySelector('label[for="r-custom-minutes"]')?.textContent.trim(),
          help: document.getElementById('r-minutes-help')?.textContent.trim(),
          unit: input?.closest('.input')?.querySelector('.suffix')?.textContent.trim(),
          visible: input ? !!(input.offsetWidth || input.offsetHeight) : false,
        };
      })()`);
      if (saved.customChecked !== 'true' || saved.presetChecked) {
        issues.push(`saved 90 no marcó Otra duración: ${JSON.stringify(saved)}`);
      }
      if (!saved.visible || saved.inputValue !== '90' || saved.inputMode !== 'numeric') {
        issues.push(`input guardado 90 incorrecto: ${JSON.stringify(saved)}`);
      }
      if (saved.label !== 'Minutos por sesión' || saved.unit !== 'min') {
        issues.push(`etiqueta/unidad incorrectas: ${JSON.stringify(saved)}`);
      }
      if (saved.help !== 'Entre 30 y 180 minutos, con descansos incluidos.') {
        issues.push(`ayuda incorrecta: ${JSON.stringify(saved.help)}`);
      }
      let ov = await overflow();
      if (ov.scrollWidth > ov.innerWidth || ov.scrollWidth > ov.clientWidth) {
        issues.push(`desborde horizontal con 90 min: scrollWidth=${ov.scrollWidth} innerWidth=${ov.innerWidth}`);
      }
      if (ov.minimal !== 5) issues.push(`controles de duración=${ov.minimal} (esperaba 5)`);
      if (issues.length) {
        failures.push({ name: 'Rutina duración guardada 90', issues });
        console.log(`FAIL Rutina duración guardada 90\n     - ${issues.join('\n     - ')}`);
      } else {
        console.log('OK   Rutina duración guardada 90  Otra duración seleccionada, input 90 visible');
      }
      await check('Rutina duración guardada 90');

      await clickText('60 min');
      await waitFor(`!document.getElementById('r-custom-minutes')`, 2000);
      await clickText('Otra duración');
      const opened = await waitFor(`document.activeElement?.id === 'r-custom-minutes'`, 2000);
      const afterPreset = await evaluate(`({ value: document.getElementById('r-custom-minutes')?.value })`);
      if (!opened || afterPreset.value !== '60') {
        issues.push(`preset→custom no enfocó/llenó con 60: ${JSON.stringify(afterPreset)} foco=${opened}`);
      }
      await fill('#r-custom-minutes', '181');
      await clickText('Actualizar rutina');
      const errorShown = await waitFor(
        `!!Array.from(document.querySelectorAll('[role="alert"]')).find((e) => e.textContent.includes('Escribe entre 30 y 180 minutos.'))`,
        3000,
      );
      const errorState = await evaluate(`(() => {
        const input = document.getElementById('r-custom-minutes');
        return {
          invalid: input?.getAttribute('aria-invalid'),
          describedby: input?.getAttribute('aria-describedby'),
          focused: document.activeElement?.id,
        };
      })()`);
      if (!errorShown || errorState.invalid !== 'true') {
        issues.push(`error de duración no se mostró/marcó: ${JSON.stringify(errorState)}`);
      }
      if (!errorState.describedby?.includes('r-minutes-error') || !errorState.describedby?.includes('r-minutes-help')) {
        issues.push(`aria-describedby incompleto: ${JSON.stringify(errorState)}`);
      }
      if (errorState.focused !== 'r-custom-minutes') {
        issues.push(`el foco no quedó en el input: ${JSON.stringify(errorState)}`);
      }
      ov = await overflow();
      if (ov.scrollWidth > ov.innerWidth || ov.scrollWidth > ov.clientWidth) {
        issues.push(`desborde horizontal en error: scrollWidth=${ov.scrollWidth} innerWidth=${ov.innerWidth}`);
      }
      await fill('#r-custom-minutes', '90');
      const cleared = await waitFor(
        `!Array.from(document.querySelectorAll('[role="alert"]')).some((e) => e.textContent.includes('Escribe entre 30 y 180 minutos.'))`,
        2000,
      );
      if (!cleared) issues.push('editar no limpió el error de duración');
      if (issues.length) {
        failures.push({ name: 'Rutina duración personalizada', issues });
        console.log(`FAIL Rutina duración personalizada\n     - ${issues.join('\n     - ')}`);
      } else {
        console.log('OK   Rutina duración personalizada  preset→custom enfoca, error inválido y edición lo limpia');
      }
    }

    // ---------- Rutina: máquinas disponibles con fotos ----------
    {
      const issues = [];
      const machineLongName =
        'Máquina de remo profesional con asiento deslizante, respaldo ajustable y pantalla de entrenamiento';
      const openRoutine = async (scenario) => {
        await load(scenario);
        await waitH1('Hoy');
        await clickSelector('button[aria-label="Rutina"]');
        await waitDocTitle('Rutina');
      };
      const leaveDirtyRoutine = async (name) => {
        await clickText('Volver a Hoy');
        await expectDialog(name, '¿Descartar la rutina nueva?', 'Seguir aquí', 'Sí, descartar');
        await clickText('Sí, descartar');
        await waitH1('Hoy');
      };

      // Vacío: ayuda, botones y sin lista.
      await openRoutine('rutina-maquinas-vacio');
      await waitFor(`document.querySelector('#r-machines-label') !== null`, 3000);
      await check('Rutina máquinas vacío');
      const vacio = await evaluate(`(() => ({
        help: document.querySelector('#r-machines-help')?.textContent.trim() || '',
        buttons: Array.from(document.querySelectorAll('.machines-field button')).map((b) => b.textContent.replace(/\\s+/g, ' ').trim()),
        rows: document.querySelectorAll('.machine-row').length,
        hasQuitarTodas: Array.from(document.querySelectorAll('.machines-field button')).some((b) => b.textContent.includes('Quitar todas')),
      }))()`);
      if (vacio.help !== 'Opcional. Toma fotos de las máquinas y la rutina usará solo esas.') issues.push(`ayuda vacía inesperada: ${JSON.stringify(vacio.help)}`);
      if (!vacio.buttons.includes('Tomar foto') || !vacio.buttons.includes('Elegir fotos') || !vacio.buttons.includes('Agregar máquina')) issues.push(`botones vacíos inesperados: ${JSON.stringify(vacio.buttons)}`);
      if (vacio.rows !== 0 || vacio.hasQuitarTodas) issues.push(`estado vacío inesperado: ${JSON.stringify(vacio)}`);
      await goBackHoy();

      // An unreadable file must leave the loading state and must not offer a retry that does nothing.
      await openRoutine('rutina-maquinas-vacio');
      await waitFor(`document.querySelector('#r-machines-label') !== null`, 3000);
      await evaluate(`(() => {
        const RealReader = window.FileReader;
        window.FileReader = class extends RealReader {
          readAsDataURL() { setTimeout(() => this.onerror && this.onerror(new Event('error')), 300); }
        };
        const input = document.querySelector('.machines-field input[multiple]');
        const dt = new DataTransfer();
        dt.items.add(new File(['x'], 'rota.jpg', { type: 'image/jpeg' }));
        input.files = dt.files;
        input.dispatchEvent(new Event('change', { bubbles: true }));
      })()`);
      if (!(await waitFor(`!!document.querySelector('.machine-busy')`, 250))) issues.push('preparar fotos no muestra progreso');
      if (!(await waitFor(`(document.querySelector('.machines-field [role="alert"]')?.textContent || '').includes('No pude')`, 2500))) issues.push('foto ilegible sin aviso');
      const unreadable = await evaluate(`({
        busy: !!document.querySelector('.machine-busy'),
        retry: Array.from(document.querySelectorAll('.machines-field [role="alert"] button')).length,
      })`);
      if (unreadable.busy || unreadable.retry !== 0) issues.push(`foto ilegible: ${JSON.stringify(unreadable)}`);
      await goBackHoy();

      // Lista con nombres largos, edición, agregar, borrar, ocultar con peso corporal y confirmar Quitar todas.
      await openRoutine('rutina-maquinas-lista');
      await waitFor(`document.querySelectorAll('.machine-row').length === 2`, 3000);
      await check('Rutina máquinas lista');
      const lista = await evaluate(`(() => ({
        values: Array.from(document.querySelectorAll('.machine-row input')).map((i) => i.value),
        deletes: Array.from(document.querySelectorAll('.machine-row .machine-remove')).map((b) => b.getAttribute('aria-label')),
        help: !!document.querySelector('#r-machines-help'),
      }))()`);
      if (lista.values[0] !== 'Prensa de piernas' || !lista.values[1]?.includes('Máquina de remo profesional')) issues.push(`valores inesperados: ${JSON.stringify(lista.values)}`);
      if (lista.deletes[0] !== 'Quitar Prensa de piernas') issues.push(`aria de borrar inesperado: ${JSON.stringify(lista.deletes)}`);
      if (lista.help) issues.push('la ayuda se muestra con la lista llena');

      // Ocultar con peso corporal conserva la lista.
      await evaluate(`(() => { const s = document.querySelector('#r-equipment'); s.value = 'bodyweight'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
      await waitFor(`document.querySelector('#r-machines-label') === null`, 2000);
      await evaluate(`(() => { const s = document.querySelector('#r-equipment'); s.value = 'full_gym'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
      await waitFor(`document.querySelectorAll('.machine-row').length === 2`, 2000);

      // Agregar máquina a mano enfoca el nuevo campo; editar no lo desenfoca.
      await clickText('Agregar máquina');
      await waitFor(`document.querySelectorAll('.machine-row').length === 3`, 2000);
      await waitFor(`document.activeElement && document.activeElement.id === 'r-machine-2'`, 2000);
      await fill('#r-machine-2', 'Mi máquina');
      const editState = await evaluate(`(() => ({
        value: document.querySelector('#r-machine-2')?.value,
        focused: document.activeElement?.id,
        pending: !!Array.from(document.querySelectorAll('main [role="status"]')).find((e) => e.textContent.includes('Cambios sin aplicar')),
      }))()`);
      if (editState.value !== 'Mi máquina' || editState.focused !== 'r-machine-2') issues.push(`edición perdió valor o foco: ${JSON.stringify(editState)}`);
      if (!editState.pending) issues.push('editar máquinas no marcó cambios sin aplicar');

      // Borrar una fila mueve el foco a la siguiente.
      await clickSelector('button[aria-label="Quitar Prensa de piernas"]');
      await waitFor(`document.querySelectorAll('.machine-row').length === 2`, 2000);
      await waitFor(`document.activeElement && document.activeElement.id === 'r-machine-0'`, 2000);
      const afterDelete = await evaluate(`Array.from(document.querySelectorAll('.machine-row input')).map((i) => i.value)`);
      if (afterDelete[0] !== machineLongName || afterDelete[1] !== 'Mi máquina') issues.push(`borrar fila inesperado: ${JSON.stringify(afterDelete)}`);

      // Quitar todas pide confirmación con la opción segura primero.
      await clickText('Quitar todas');
      await expectDialog('Rutina máquinas confirmar', '¿Quitar todas las máquinas?', 'Conservar', 'Sí, quitar todas');
      await clickText('Conservar');
      await waitFor(`document.querySelectorAll('.machine-row').length === 2`, 2000);
      await clickText('Quitar todas');
      await expectDialog('Rutina máquinas confirmar 2', '¿Quitar todas las máquinas?', 'Conservar', 'Sí, quitar todas');
      await clickText('Sí, quitar todas');
      await waitFor(`document.querySelectorAll('.machine-row').length === 0`, 2000);
      await waitFor(`document.querySelector('#r-machines-help') !== null`, 2000);
      await waitFor(`document.activeElement && document.activeElement.id === 'r-machine-add'`, 2000);

      // 320 px: sin desborde horizontal y tozos de al menos 44 px.
      await evaluate(`(() => { const s = document.querySelector('#r-equipment'); return true; })()`);
      await cdp.send('Emulation.setDeviceMetricsOverride', { width: 320, height: 800, deviceScaleFactor: 2, mobile: true });
      await evaluate(`(() => {
        const add = document.querySelector('#r-machine-add');
        if (add) add.click();
        return true;
      })()`);
      await waitFor(`document.querySelectorAll('.machine-row').length === 1`, 2000);
      await fill('#r-machine-0', machineLongName);
      await sleep(120);
      const mobile = await evaluate(`(() => {
        const doc = document.documentElement;
        const targets = Array.from(document.querySelectorAll('.machines-field .btn, .machine-remove')).map((b) => {
          const r = b.getBoundingClientRect();
          return { w: Math.round(r.width), h: Math.round(r.height), text: b.textContent.trim() || b.getAttribute('aria-label') || '' };
        });
        const small = targets.filter((t) => t.w < 44 || t.h < 44);
        const rowInput = document.querySelector('.machine-row input');
        return {
          scrollWidth: doc.scrollWidth,
          innerWidth: window.innerWidth,
          clientWidth: doc.clientWidth || window.innerWidth,
          rowWidth: Math.round(document.querySelector('.machine-row')?.getBoundingClientRect().width || 0),
          inputScroll: rowInput ? rowInput.scrollWidth : 0,
          inputClient: rowInput ? rowInput.clientWidth : 0,
          small,
        };
      })()`);
      if (mobile.scrollWidth > mobile.innerWidth + 1 || mobile.scrollWidth > mobile.clientWidth + 1) {
        issues.push(`desborde horizontal 320px: scrollWidth=${mobile.scrollWidth} innerWidth=${mobile.innerWidth}`);
      }
      if (mobile.small.length) issues.push(`objetivos táctiles pequeños: ${JSON.stringify(mobile.small)}`);
      if (mobile.inputClient > 0 && mobile.inputScroll < mobile.inputClient) issues.push(`input sin espacio para desplazar nombre largo: ${JSON.stringify(mobile)}`);
      await evaluate(`document.querySelector('main h1')?.focus(); true`);
      await check('Rutina máquinas 320');
      await cdp.send('Emulation.setDeviceMetricsOverride', { width: 360, height: 800, deviceScaleFactor: 2, mobile: true });
      await leaveDirtyRoutine('Rutina máquinas salir con cambios');

      // Cargando: Cancelar ignora un resultado tardío.
      await openRoutine('rutina-maquinas-cargando');
      await waitFor(`document.querySelector('#r-machines-label') !== null`, 3000);
      await setFiles('input[aria-label="Elegir fotos de máquinas"]', 1);
      const sawLoading = await waitFor(`document.querySelector('.machine-busy')?.textContent.includes('Identificando máquinas…')`, 2500);
      if (!sawLoading) issues.push('no apareció Identificando máquinas…');
      const loadingOk = await waitFor(`!!Array.from(document.querySelectorAll('.machine-busy button')).find((b) => b.textContent.trim() === 'Cancelar')`, 1500);
      if (!loadingOk) issues.push('no apareció el botón Cancelar durante el análisis');
      await check('Rutina máquinas cargando');
      await clickText('Cancelar');
      await waitFor(`document.querySelector('.machine-busy') === null`, 1500);
      await sleep(2000);
      const afterCancel = await evaluate(`({
        rows: document.querySelectorAll('.machine-row').length,
        calls: (window.__recognizeMachinesCalls || []).length,
      })`);
      if (afterCancel.rows !== 0) issues.push(`resultado tardío tras cancelar alteró la lista: ${JSON.stringify(afterCancel)}`);
      if (afterCancel.calls < 1) issues.push('no se llamó recognize_machines');
      await goBackHoy();

      // Error: mensaje amigable, conserva lista y reintenta sin perderla.
      await openRoutine('rutina-maquinas-error');
      await waitFor(`document.querySelectorAll('.machine-row').length === 1`, 3000);
      await setFiles('input[aria-label="Elegir fotos de máquinas"]', 1);
      await waitFor(`!!document.querySelector('.machines-field [role="alert"]')`, 3000);
      const errorState = await evaluate(`(() => ({
        text: document.querySelector('.machines-field [role="alert"]')?.textContent.replace(/\\s+/g, ' ').trim() || '',
        rows: Array.from(document.querySelectorAll('.machine-row input')).map((i) => i.value),
        retry: !!Array.from(document.querySelectorAll('.machines-field button')).find((b) => b.textContent.trim() === 'Reintentar'),
      }))()`);
      if (!errorState.retry) issues.push('error de máquinas sin Reintentar');
      if (errorState.rows.length !== 1 || errorState.rows[0] !== 'Prensa de piernas') issues.push(`error perdió la lista: ${JSON.stringify(errorState.rows)}`);
      if (!/rechaz|saturad/i.test(errorState.text)) issues.push(`mensaje de error inesperado: ${JSON.stringify(errorState.text)}`);
      await check('Rutina máquinas error');
      await clickText('Reintentar');
      await waitFor(`Array.from(document.querySelectorAll('main [role="status"]')).some((e) => e.textContent.includes('Encontramos 2 máquinas. Revisa la lista antes de crear la rutina.'))`, 3000);
      const retried = await evaluate(`({
        values: Array.from(document.querySelectorAll('.machine-row input')).map((i) => i.value),
        calls: (window.__recognizeMachinesCalls || []).length,
        alert: !!document.querySelector('.machines-field [role="alert"]'),
      })`);
      if (JSON.stringify(retried.values) !== JSON.stringify(['Prensa de piernas', 'Polea alta'])) issues.push(`reintento no fusionó sin duplicar: ${JSON.stringify(retried.values)}`);
      if (retried.calls !== 2 || retried.alert) issues.push(`reintento inesperado: ${JSON.stringify(retried)}`);
      await leaveDirtyRoutine('Rutina máquinas salir tras reintento');

      // Sin resultados: mensaje exacto y aviso de más de 6 fotos.
      await openRoutine('rutina-maquinas-sin-resultados');
      await waitFor(`document.querySelector('#r-machines-label') !== null`, 3000);
      await setFiles('input[aria-label="Elegir fotos de máquinas"]', 7);
      const emptyOk = await waitFor(`Array.from(document.querySelectorAll('main [role="status"]')).some((e) => e.textContent.includes('No reconocimos máquinas en esas fotos. Prueba con más luz o escríbelas a mano.'))`, 3000);
      if (!emptyOk) issues.push('no apareció el mensaje de sin resultados');
      const noteOk = await waitFor(`Array.from(document.querySelectorAll('main [role="status"]')).some((e) => e.textContent.includes('Solo usamos las primeras 6 fotos.'))`, 2000);
      if (!noteOk) issues.push('no avisó que solo usa las primeras 6 fotos');
      const noResults = await evaluate(`({
        rows: document.querySelectorAll('.machine-row').length,
        lastCount: (window.__recognizeMachinesCalls || []).slice(-1)[0]?.count ?? -1,
        help: !!document.querySelector('#r-machines-help'),
      })`);
      if (noResults.rows !== 0 || noResults.lastCount !== 6 || !noResults.help) issues.push(`sin resultados inesperado: ${JSON.stringify(noResults)}`);
      await check('Rutina máquinas sin resultados');
      await goBackHoy();

      if (issues.length) {
        failures.push({ name: 'Rutina máquinas disponibles', issues });
        console.log(`FAIL Rutina máquinas disponibles\n     - ${issues.join('\n     - ')}`);
      } else {
        console.log('OK   Rutina máquinas disponibles  vacío, lista larga, foco, confirmación, cargando/cancelar, error/reintento y sin resultados');
      }
    }

    // ---------- Buscando: error real y producto 404 ----------
    {
      const issues = [];
      await load('lookup-error');
      await waitH1('Hoy');
      await openTodayBarcode();
      await goManualCodeAndSearch('7709027046062');
      const errorTitleOk = await waitFor(
        `document.querySelector('main h1.title')?.textContent.trim() === 'No se pudo buscar'`,
        3000,
      );
      await waitFor(
        `!!Array.from(document.querySelectorAll('main .notice h2')).find((h) => h.textContent.includes('No pude buscar el producto'))`,
        3000,
      );
      const errorState = await evaluate(`(() => {
        const text = document.querySelector('main')?.textContent || '';
        const buttons = Array.from(document.querySelectorAll('main nav.dock button')).map((b) => b.textContent.trim());
        return {
          title: document.querySelector('main h1.title')?.textContent.trim(),
          chip: document.querySelector('main .code-chip')?.textContent.trim(),
          hasSearchingHeading: text.includes('Consultando Open Food Facts…'),
          hasSearchingBody: text.includes('Solo se envía el número del código, nada más.'),
          buttons,
        };
      })()`);
      if (!errorTitleOk || errorState.title !== 'No se pudo buscar') {
        issues.push(`título de error incorrecto: ${JSON.stringify(errorState.title)}`);
      }
      if (errorState.chip !== '7709027046062') {
        issues.push(`chip de código perdido en error: ${JSON.stringify(errorState.chip)}`);
      }
      if (errorState.hasSearchingHeading || errorState.hasSearchingBody) {
        issues.push('el estado de error sigue mostrando el texto de búsqueda en curso');
      }
      if (JSON.stringify(errorState.buttons) !== JSON.stringify(['Reintentar', 'Cancelar'])) {
        issues.push(`botones de error inesperados: ${JSON.stringify(errorState.buttons)}`);
      }
      if (issues.length) {
        failures.push({ name: 'Buscando error', issues });
        console.log(`FAIL Buscando error\n     - ${issues.join('\n     - ')}`);
      } else {
        console.log('OK   Buscando error  título "No se pudo buscar", chip, tarjeta, Reintentar y Cancelar sin texto de espera');
      }

      const notFoundIssues = [];
      await load('product-404');
      await waitH1('Hoy');
      await openTodayBarcode();
      await goManualCodeAndSearch('7709027046062');
      await waitDocTitle('Producto', 6000);
      const notFoundOk = await waitFor(
        `!!Array.from(document.querySelectorAll('main .notice h2')).find((h) => h.textContent.includes('No encontré este código'))`,
        3000,
      );
      const notFound = await evaluate(`(() => ({
        chip: document.querySelector('main .code-chip')?.textContent.trim(),
        buttons: Array.from(document.querySelectorAll('main nav.dock button')).map((b) => b.textContent.trim()),
      }))()`);
      if (!notFoundOk) notFoundIssues.push('no apareció el aviso No encontré este código');
      if (notFound.chip !== '7709027046062') {
        notFoundIssues.push(`chip incorrecto en no encontrado: ${JSON.stringify(notFound.chip)}`);
      }
      if (JSON.stringify(notFound.buttons) !== JSON.stringify(['Leer etiqueta', 'Escribir'])) {
        notFoundIssues.push(`opciones de creación inesperadas: ${JSON.stringify(notFound.buttons)}`);
      }
      if (notFoundIssues.length) {
        failures.push({ name: 'Producto 404', issues: notFoundIssues });
        console.log(`FAIL Producto 404\n     - ${notFoundIssues.join('\n     - ')}`);
      } else {
        console.log('OK   Producto 404  aviso de no encontrado, código conservado y opciones Leer etiqueta/Escribir');
      }
    }

    // ---------- S40: varios alimentos en una sola comida ----------
    {
      const issues = [];
      const snap = () => evaluate(`(() => {
        const num = (s) => Number(String(s || '').replace(/[^0-9-]/g, '')) || 0;
        const items = Array.from(document.querySelectorAll('main .item')).map((el) => ({
          name: el.querySelector('.name')?.textContent.trim() || '',
          grams: el.querySelector('input')?.value || '',
          kcal: num(el.querySelector('.kcal')?.textContent || ''),
          aria: el.getAttribute('aria-label') || '',
          remove: el.querySelector('.item-remove')?.getAttribute('aria-label') || null,
        }));
        const debit = num(document.querySelector('main .debit-total')?.textContent || '');
        const after = num(document.querySelector('main .after-total')?.textContent || '');
        return {
          items,
          debit,
          after,
          photo: document.querySelector('main .review-photo img')?.getAttribute('src') || null,
          quotes: Array.from(document.querySelectorAll('main .review-texts .quote p')).map((p) => p.textContent.trim()),
          add: !!Array.from(document.querySelectorAll('main button')).find((b) => b.textContent.trim() === 'Añadir otro alimento'),
        };
      })()`);
      const startBarcodeReview = async (scenario, expectedName = 'Chocolate') => {
        await load(scenario);
        await waitH1('Hoy');
        await openTodayBarcode();
        await goManualCodeAndSearch('7702004003508');
        await waitDocTitle('Producto', 6000);
        await waitH1(expectedName, 6000);
        await clickText('Revisar y guardar');
        await waitH1('Revisa y guarda', 6000);
      };
      const openAdd = async () => {
        await clickText('Añadir otro alimento');
        await waitFor(`!!document.querySelector('[data-dialog-kind="choice"]')`, 2000);
      };
      const addBarcodeFromReview = async (code = '7702004003508', expectedName = 'Chocolate', grams = null) => {
        await openAdd();
        await clickText('Escanear código');
        await waitH1('Escanear código');
        await clickText('Número');
        await waitH1('Número del código');
        await fill('#bc', code);
        await clickText('Buscar producto');
        await waitDocTitle('Producto', 6000);
        await waitH1(expectedName, 6000);
        if (grams !== null) await fill('.grams-row input', grams);
        await clickText('Revisar y guardar');
        await waitH1('Revisa y guarda', 6000);
      };
      const addTextFromReview = async (description) => {
        await openAdd();
        await clickText('Escribir');
        await waitH1('Nueva comida');
        await fill('#meal-text', description);
        await clickText('Estimar comida');
        await waitH1('Revisa y guarda', 7000);
      };

      // 1) Barcode + barcode (same product twice), edited grams, one save, product photo.
      await startBarcodeReview('s40');
      let state = await snap();
      if (state.items.length !== 1 || state.items[0].remove !== null || !state.add) {
        issues.push(`revisión inicial S40 inesperada: ${JSON.stringify(state)}`);
      }
      await fill('main .item input', '45');
      await addBarcodeFromReview('7702004003508', 'Chocolate', '60');
      await waitFor(`String(history.state || '').split('|').filter((x) => x === 'revisar').length === 1`, 2000);
      const historyState = await evaluate(`String(history.state || '')`);
      state = await snap();
      const revisarCount = historyState.split('|').filter((x) => x === 'revisar').length;
      if (revisarCount !== 1 || !historyState.endsWith('revisar')) {
        issues.push(`historial con Revisar duplicado o inestable: ${historyState}`);
      }
      if (state.items.length !== 2 || state.items[0].grams !== '45' || state.items[1].grams !== '60') {
        issues.push(`barcode+barcode no conservó gramos/orden: ${JSON.stringify(state.items)}`);
      }
      if (!state.items.every((i) => i.name.includes('Chocolate') && i.remove === `Quitar ${i.name}`)) {
        issues.push(`filas barcode+barcode inesperadas: ${JSON.stringify(state.items)}`);
      }
      if (!state.items[0].aria.includes('modificado sin guardar')) issues.push('la primera fila editada perdió su marca');
      if (state.debit !== 478 || state.after !== 657) issues.push(`totales barcode+barcode: debit=${state.debit} after=${state.after}`);
      if (state.photo !== await evaluate('window.__productPhoto')) issues.push('foto de producto incorrecta en revisión');
      await clickText('Guardar comida');
      await waitH1('Hoy');
      const savedOne = await evaluate(`window.__savedMeals || []`);
      const productPhoto = await evaluate('window.__productPhoto');
      if (savedOne.length !== 1) issues.push(`save_meal llamado ${savedOne.length} veces`);
      const mealOne = savedOne[0] || { items: [] };
      if ((mealOne.items || []).length !== 2 || mealOne.items[0].grams !== 45 || mealOne.items[1].grams !== 60 ||
          !mealOne.items[0].name.includes('Chocolate') || !mealOne.items[1].name.includes('Chocolate')) {
        issues.push(`payload guardado barcode+barcode: ${JSON.stringify(mealOne)}`);
      }
      if (mealOne.photo !== productPhoto) issues.push('el payload no guardó la imagen del producto');
      await clickSelector('button[aria-label="Escribir comida"]');
      await waitH1('Nueva comida');
      await fill('#meal-text', 'Comida nueva');
      await clickText('Estimar comida');
      await waitH1('Revisa y guarda', 7000);
      const nextMeal = await snap();
      if (nextMeal.items.length !== 2 || nextMeal.items.some((i) => i.name.includes('Chocolate'))) {
        issues.push(`la siguiente comida tras guardar no empezó vacía: ${JSON.stringify(nextMeal.items)}`);
      }

      // 2) Barcode + text, edited grams survive, remove middle item and discard everything.
      await startBarcodeReview('s40');
      await fill('main .item input', '45');
      await addTextFromReview('Una manzana');
      state = await snap();
      if (state.items.length !== 3 ||
          !state.items[0].name.includes('Chocolate') || !state.items[1].name.includes('Arroz con pollo') ||
          !state.items[2].name.includes('Ensalada') || state.items[0].grams !== '45') {
        issues.push(`barcode+text orden/gramos inesperado: ${JSON.stringify(state.items)}`);
      }
      if (state.photo !== await evaluate('window.__productPhoto')) issues.push('barcode+text no mostró la foto del producto');
      if (state.debit !== 740 || state.after !== 395) issues.push(`totales barcode+text: debit=${state.debit} after=${state.after}`);
      await clickSelector('button[aria-label="Quitar Arroz con pollo"]');
      await expectDialog('S40 quitar alimento', '¿Quitar este alimento?', 'Seguir aquí', 'Sí, quitar');
      await clickText('Seguir aquí');
      await waitFor(`!document.querySelector('[role="alertdialog"]')`, 2000);
      await sleep(60);
      if ((await snap()).items.length !== 3) issues.push('la opción segura no conservó los 3 alimentos');
      await clickSelector('button[aria-label="Quitar Arroz con pollo"]');
      await waitFor(`!!document.querySelector('[role="alertdialog"]')`, 2000);
      await clickText('Sí, quitar');
      await waitFor(`document.querySelectorAll('main .item').length === 2`, 2000);
      await sleep(60);
      state = await snap();
      if (state.items.length !== 2 || !state.items[0].name.includes('Chocolate') || !state.items[1].name.includes('Ensalada')) {
        issues.push(`quitar el del medio dejó filas incorrectas: ${JSON.stringify(state.items)}`);
      }
      await evaluate(`(() => {
        const el = document.querySelectorAll('main .item input')[1];
        const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
        setter.call(el, '200');
        el.dispatchEvent(new Event('input', { bubbles: true }));
        el.dispatchEvent(new Event('change', { bubbles: true }));
        return true;
      })()`);
      await sleep(80);
      const editedRows = await evaluate(`Array.from(document.querySelectorAll('main .item')).map((el) => ({ name: el.querySelector('.name')?.textContent.trim(), grams: el.querySelector('input')?.value }))`);
      if (editedRows[0]?.grams !== '45' || editedRows[1]?.grams !== '200' || !editedRows[1].name.includes('Ensalada')) {
        issues.push(`editar tras quitar el del medio afectó otra fila: ${JSON.stringify(editedRows)}`);
      }
      await clickSelector('button[aria-label="Quitar Ensalada"]');
      await waitFor(`!!document.querySelector('[role="alertdialog"]')`, 2000);
      await clickText('Sí, quitar');
      await waitFor(`document.querySelectorAll('main .item').length === 1`, 2000);
      await sleep(60);
      state = await snap();
      if (state.items.length !== 1 || state.items[0].remove !== null) {
        issues.push(`con un solo alimento no debe aparecer Quitar: ${JSON.stringify(state.items)}`);
      }
      await clickSelector('button[aria-label="Descartar comida"]');
      await expectDialog('S40 descartar comida', '¿Descartar esta comida?', 'Seguir aquí', 'Sí, descartar');
      await clickText('Sí, descartar');
      await waitH1('Hoy');
      await clickSelector('button[aria-label="Escribir comida"]');
      await waitH1('Nueva comida');
      await fill('#meal-text', 'Otra comida');
      await clickText('Estimar comida');
      await waitH1('Revisa y guarda', 7000);
      const afterDiscard = await snap();
      if (afterDiscard.items.length !== 2 || afterDiscard.items.some((i) => i.name.includes('Chocolate'))) {
        issues.push(`no se limpió el borrador al descartar: ${JSON.stringify(afterDiscard.items)}`);
      }

      // 3) Barcode + photo: user photo beats product photo, saved in one call with all items.
      await startBarcodeReview('s40');
      await openAdd();
      await clickText('Elegir de la galería');
      await waitFor(`!document.querySelector('[data-dialog-kind="choice"]')`, 2000);
      await sleep(60);
      await setFile('main input[aria-label="Elegir foto de la galería"]');
      // The review is still on screen until the analysis starts: wait for its result.
      await waitFor(`document.querySelectorAll('main .item').length === 3`, 9000);
      await waitH1('Revisa y guarda', 7000);
      state = await snap();
      const userPhoto = state.photo;
      if (state.items.length !== 3) issues.push(`barcode+photo items=${state.items.length}`);
      if (!userPhoto || !userPhoto.startsWith('data:image/') || userPhoto === await evaluate('window.__productPhoto')) {
        issues.push('la foto del usuario no reemplazó a la del producto');
      }
      await clickText('Guardar comida');
      await waitH1('Hoy');
      const savedPhoto = await evaluate(`window.__savedMeals || []`);
      const mealPhoto = savedPhoto[0] || { items: [] };
      if (savedPhoto.length !== 1 || (mealPhoto.items || []).length !== 3 ||
          !mealPhoto.items[0].name.includes('Chocolate') ||
          !mealPhoto.items[1].name.includes('Arroz con pollo') ||
          !mealPhoto.items[2].name.includes('Ensalada')) {
        issues.push(`payload barcode+photo inesperado: ${JSON.stringify(savedPhoto)}`);
      }
      if (mealPhoto.photo !== userPhoto) issues.push('el payload no priorizó la foto del usuario');

      // 4) Barcode + text + text without product photo: one quote per text attempt, no photo.
      await startBarcodeReview('product-plain', 'Avena en hojuelas');
      await addTextFromReview('Primer texto');
      await addTextFromReview('Segundo texto');
      state = await snap();
      if (state.items.length !== 5 || state.photo !== null ||
          JSON.stringify(state.quotes) !== JSON.stringify(['Primer texto', 'Segundo texto'])) {
        issues.push(`textos mixtos sin foto incorrectos: ${JSON.stringify({ items: state.items.length, photo: state.photo, quotes: state.quotes })}`);
      }
      await clickText('Guardar comida');
      await waitH1('Hoy');
      const savedTextOnly = await evaluate(`window.__savedMeals || []`);
      if (savedTextOnly.length !== 1 || savedTextOnly[0]?.photo !== null || (savedTextOnly[0]?.items || []).length !== 5) {
        issues.push(`payload mixto sin foto incorrecto: ${JSON.stringify(savedTextOnly)}`);
      }

      // 5) Cancel mid-analysis: returns to previous review and ignores the late answer.
      await startBarcodeReview('s40-slow');
      await openAdd();
      await clickText('Escribir');
      await waitH1('Nueva comida');
      await fill('#meal-text', 'Intento lento');
      await clickText('Estimar comida');
      await waitFor(`!!Array.from(document.querySelectorAll('main h2')).find((h) => h.textContent.includes('Identificando'))`, 2000);
      await clickSelector('button[aria-label="Cancelar"]');
      const cancelCopy = await expectDialog('S40 cancelar añadir', '¿Cancelar el nuevo alimento?', 'Seguir aquí', 'Sí, cancelar');
      if (/se pierde la comida|no se guarda ninguna comida/i.test(cancelCopy?.text || '')) {
        issues.push(`aviso de cancelar menciona perder la comida: ${cancelCopy?.text}`);
      }
      await clickText('Sí, cancelar');
      await waitH1('Revisa y guarda');
      state = await snap();
      if (state.items.length !== 1 || !state.items[0].name.includes('Chocolate')) {
        issues.push(`cancelar análisis alteró la revisión: ${JSON.stringify(state.items)}`);
      }
      await sleep(1700);
      state = await snap();
      if (state.items.length !== 1) issues.push(`respuesta tardía añadió alimentos: ${JSON.stringify(state.items)}`);

      // 6) Network error while adding then going back to review.
      await startBarcodeReview('s40-error');
      await openAdd();
      await clickText('Escribir');
      await waitH1('Nueva comida');
      await fill('#meal-text', 'Sin red');
      await clickText('Estimar comida');
      await waitFor(`!!Array.from(document.querySelectorAll('[role="alert"]')).find((e) => e.textContent.includes('Sin conexión'))`, 5000);
      await clickText('Descartar');
      const errorBackCopy = await expectDialog('S40 cancelar tras error', '¿Cancelar el nuevo alimento?', 'Seguir aquí', 'Sí, cancelar');
      if (/se pierde la comida|no se guarda ninguna comida/i.test(errorBackCopy?.text || '')) {
        issues.push(`aviso tras error menciona perder la comida: ${errorBackCopy?.text}`);
      }
      await clickText('Sí, cancelar');
      await waitH1('Revisa y guarda');
      state = await snap();
      if (state.items.length !== 1 || !state.items[0].name.includes('Chocolate')) {
        issues.push(`error de red alteró la revisión: ${JSON.stringify(state.items)}`);
      }

      // 7) Product not found then back (button and system back) returns to review.
      await startBarcodeReview('s40-404-second');
      await openAdd();
      await clickText('Escanear código');
      await waitH1('Escanear código');
      await clickText('Número');
      await waitH1('Número del código');
      await fill('#bc', '7702004003508');
      await clickText('Buscar producto');
      await waitDocTitle('Producto', 6000);
      const notFoundOk = await waitFor(`!!Array.from(document.querySelectorAll('main .notice h2')).find((h) => h.textContent.includes('No encontré este código'))`, 3000);
      if (!notFoundOk) issues.push('no apareció No encontré este código mientras se añadía');
      await clickSelector('button[aria-label="Escanear otro"]');
      await waitH1('Escanear código', 4000);
      const rescanHistory = await evaluate(`String(history.state || '')`);
      if (!/\|revisar\|escanear$/.test(rescanHistory)) {
        issues.push(`«Escanear otro» perdió la revisión: ${rescanHistory}`);
      }
      await browserBack();
      await waitH1('Revisa y guarda', 4000);
      state = await snap();
      if (state.items.length !== 1 || !state.items[0].name.includes('Chocolate')) {
        issues.push(`volver tras producto no encontrado alteró la revisión: ${JSON.stringify(state.items)}`);
      }
      await openAdd();
      await clickText('Escanear código');
      await waitH1('Escanear código');
      await clickText('Número');
      await waitH1('Número del código');
      await fill('#bc', '7702004003508');
      await clickText('Buscar producto');
      await waitDocTitle('Producto', 6000);
      await waitFor(`!!Array.from(document.querySelectorAll('main .notice h2')).find((h) => h.textContent.includes('No encontré este código'))`, 3000);
      await browserBack();
      await waitH1('Revisa y guarda', 4000);
      state = await snap();
      if (state.items.length !== 1) issues.push(`atrás del sistema tras 404 alteró la revisión: ${JSON.stringify(state.items)}`);

      // 8) Product created while adding (not found -> manual) appends to the draft.
      await startBarcodeReview('s40-404-second');
      await openAdd();
      await clickText('Escanear código');
      await waitH1('Escanear código');
      await clickText('Número');
      await waitH1('Número del código');
      await fill('#bc', '7709027046062');
      await clickText('Buscar producto');
      await waitDocTitle('Producto', 6000);
      await waitFor(`!!Array.from(document.querySelectorAll('main .notice h2')).find((h) => h.textContent.includes('No encontré este código'))`, 3000);
      await clickText('Escribir');
      await waitH1('Datos del producto', 5000);
      await fill('#pn', 'Galleta casera');
      await fill('#pk', '400');
      await fill('#pp', '30');
      await clickText('Guardar y usar');
      await waitH1('Galleta casera', 6000);
      await clickText('Revisar y guardar');
      await waitH1('Revisa y guarda', 6000);
      state = await snap();
      if (state.items.length !== 2 || !state.items[0].name.includes('Chocolate') ||
          !state.items[1].name.includes('Galleta casera')) {
        issues.push(`producto creado al añadir no se sumó: ${JSON.stringify(state.items)}`);
      }

      // 9) Dictation option only appears when a model is installed; Cancelar closes the chooser.
      await load('dictation-ok');
      await waitH1('Hoy');
      await clickSelector('button[aria-label="Escribir comida"]');
      await waitH1('Nueva comida');
      await fill('#meal-text', 'Una pera');
      await clickText('Estimar comida');
      await waitH1('Revisa y guarda', 7000);
      await openAdd();
      const dictationDialog = await evaluate(`(() => {
        const d = document.querySelector('[data-dialog-kind="choice"]');
        return Array.from(d?.querySelectorAll('button') || []).map((b) => b.textContent.replace(/\\s+/g, ' ').trim());
      })()`);
      if (!dictationDialog.includes('Dictar') ||
          !dictationDialog.includes('Tomar foto') || !dictationDialog.includes('Elegir de la galería') ||
          !dictationDialog.includes('Escribir') || !dictationDialog.includes('Escanear código') ||
          !dictationDialog.includes('Cancelar')) {
        issues.push(`diálogo con dictado disponible incorrecto: ${JSON.stringify(dictationDialog)}`);
      }
      await clickText('Cancelar');
      await waitFor(`!document.querySelector('[data-dialog-kind="choice"]')`, 2000);
      await waitH1('Revisa y guarda');

      // 10) Back from Review asks once for the whole meal; discard clears everything.
      await startBarcodeReview('s40');
      await addTextFromReview('Otra cosa');
      await browserBack();
      await expectDialog('S40 atrás desde revisar', '¿Descartar esta comida?', 'Seguir aquí', 'Sí, descartar');
      await clickText('Sí, descartar');
      await waitH1('Hoy');

      // 10b) No AI key: the reviewed food stays and the reason is shown.
      await startBarcodeReview('s40-nokey');
      await openAdd();
      await clickText('Escribir');
      await waitH1('Nueva comida');
      await fill('#meal-text', 'Una pera');
      await clickText('Estimar comida');
      await waitH1('Revisa y guarda', 7000);
      const noKey = await evaluate(`document.querySelector('main .hint[role="alert"]')?.textContent || ''`);
      if (!noKey.includes('clave de IA')) issues.push(`añadir sin clave no explicó el motivo: ${noKey}`);
      if ((await snap()).items.length !== 1) issues.push('añadir sin clave alteró la revisión');

      // 10c) Deleting an own product while adding goes back to the scanner with the meal intact.
      await startBarcodeReview('product-custom');
      await openAdd();
      await clickText('Escanear código');
      await waitH1('Escanear código');
      await clickText('Número');
      await waitH1('Número del código');
      await fill('#bc', '7702004003508');
      await clickText('Buscar producto');
      await waitDocTitle('Producto', 6000);
      await clickText('Corregir datos');
      await waitH1('Datos del producto', 5000);
      await clickText('Borrar producto guardado');
      await waitFor(`!!document.querySelector('[role="alertdialog"]')`, 2000);
      await clickText('Sí, borrar');
      await waitH1('Escanear código', 4000);
      await browserBack();
      await waitH1('Revisa y guarda', 4000);
      if ((await snap()).items.length !== 1) issues.push('borrar un producto propio al añadir perdió la comida');

      // 10d) A photo that finishes loading after saving must not touch anything.
      await startBarcodeReview('s40');
      await evaluate(`(() => {
        const original = FileReader.prototype.readAsDataURL;
        FileReader.prototype.readAsDataURL = function (file) { setTimeout(() => original.call(this, file), 1500); };
        return true;
      })()`);
      await setFile('main input[aria-label="Elegir foto de la galería"]');
      await clickText('Guardar comida');
      await waitH1('Hoy');
      await sleep(2000);
      await waitH1('Hoy', 500);
      if ((await evaluate(`(window.__savedMeals || []).length`)) !== 1) issues.push('una foto tardía cambió lo guardado');

      // 11) 320 px layout: review rows, add button, chooser and remove confirmation without clipping.
      await cdp.send('Emulation.setDeviceMetricsOverride', { width: 320, height: 800, deviceScaleFactor: 2, mobile: true });
      await startBarcodeReview('s40');
      await addTextFromReview('Adaptable');
      await check('S40 Revisa 320');
      const mobileReview = await evaluate(`(() => {
        const doc = document.documentElement;
        const buttons = Array.from(document.querySelectorAll('main .item-remove, main .review-add .btn')).map((b) => {
          const r = b.getBoundingClientRect();
          return { text: b.textContent.trim() || b.getAttribute('aria-label') || '', w: Math.round(r.width), h: Math.round(r.height) };
        });
        return {
          scrollWidth: doc.scrollWidth,
          innerWidth: window.innerWidth,
          small: buttons.filter((b) => b.h < 44 || b.w < 44),
        };
      })()`);
      if (mobileReview.scrollWidth > mobileReview.innerWidth + 1) issues.push(`desborde horizontal S40 320px: ${JSON.stringify(mobileReview)}`);
      if (mobileReview.small.length) issues.push(`objetivos táctiles pequeños S40 320px: ${JSON.stringify(mobileReview.small)}`);
      await openAdd();
      await check('S40 diálogo añadir 320');
      const mobileDialog = await evaluate(`(() => {
        const d = document.querySelector('[data-dialog-kind="choice"]');
        const doc = document.documentElement;
        const buttons = Array.from(d?.querySelectorAll('button') || []).map((b) => {
          const r = b.getBoundingClientRect();
          return { text: b.textContent.replace(/\\s+/g, ' ').trim(), w: Math.round(r.width), h: Math.round(r.height), clipped: b.scrollWidth > b.clientWidth };
        });
        return { scrollWidth: doc.scrollWidth, innerWidth: window.innerWidth, buttons };
      })()`);
      if (mobileDialog.scrollWidth > mobileDialog.innerWidth + 1) issues.push(`desborde horizontal diálogo S40 320px: ${JSON.stringify(mobileDialog)}`);
      if ((mobileDialog.buttons || []).some((b) => b.h < 44 || b.w < 44 || b.clipped)) {
        issues.push(`botones del diálogo S40 cortados/pequeños a 320px: ${JSON.stringify(mobileDialog.buttons)}`);
      }
      await clickText('Cancelar');
      await waitFor(`!document.querySelector('[data-dialog-kind="choice"]')`, 2000);
      await clickSelector('button[aria-label="Quitar Ensalada"]');
      await waitFor(`!!document.querySelector('[role="alertdialog"]')`, 2000);
      await check('S40 quitar 320');
      await clickText('Seguir aquí');
      await waitFor(`!document.querySelector('[role="alertdialog"]')`, 2000);
      await cdp.send('Emulation.setDeviceMetricsOverride', { width: 360, height: 800, deviceScaleFactor: 1, mobile: true });

      if (issues.length) {
        failures.push({ name: 'S40 varios alimentos', issues });
        console.log(`FAIL S40 varios alimentos\n     - ${issues.join('\n     - ')}`);
      } else {
        console.log('OK   S40 varios alimentos  añadir por foto/texto/dictado/código, conserva gramos, quita filas, una sola comida y una sola foto');
      }
    }

    // ---------- S43: cuenta y nube ----------
    {
      const issues = [];
      const phraseWords = [
        'abeja', 'barco', 'cielo', 'dedo', 'eco', 'farol', 'gato', 'hielo',
        'isla', 'jabón', 'lápiz', 'mano', 'nube', 'oveja', 'pan', 'queso',
        'río', 'sol', 'taza', 'uva', 'vaso', 'yate', 'zorro', 'árbol',
      ];
      const phraseInput = phraseWords
        .map((word, i) => (i % 2 === 0 ? `${i + 1}. ${word.toUpperCase()}` : `${i + 1}) ${word}`))
        .join('\n');
      const openCloudRow = async () => {
        const ok = await evaluate(`(() => {
          const b = Array.from(document.querySelectorAll('main button.nav-row')).find((x) => x.textContent.includes('Cuenta y nube'));
          if (!b) return false;
          b.click();
          return true;
        })()`);
        if (!ok) throw new Error('No encontré la fila Cuenta y nube');
      };
      const checkAllConsent = async () => {
        await evaluate(`(() => {
          for (const c of document.querySelectorAll('main input[type="checkbox"]')) {
            if (!c.checked) c.click();
          }
          return true;
        })()`);
        await sleep(60);
      };
      const activeElementText = async () => evaluate(`document.activeElement?.textContent?.replace(/\\s+/g, ' ').trim() || ''`);
      const pressEscape = async () => {
        await evaluate(`document.querySelector('[role="alertdialog"]')?.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true })); true`);
        await waitFor(`!document.querySelector('[role="alertdialog"]')`, 2000);
      };
      const overflowCheck = async (label) => {
        await cdp.send('Emulation.setDeviceMetricsOverride', { width: 320, height: 800, deviceScaleFactor: 2, mobile: true });
        await sleep(120);
        const metrics = await evaluate(`(() => {
          const doc = document.documentElement;
          const buttons = Array.from(document.querySelectorAll('main button, main a[href]')).filter((b) => !b.closest('[aria-hidden="true"]')).map((b) => {
            const r = b.getBoundingClientRect();
            return { text: (b.getAttribute('aria-label') || b.textContent || '').replace(/\\s+/g, ' ').trim(), w: Math.round(r.width), h: Math.round(r.height), clipped: b.scrollWidth > b.clientWidth + 1 };
          });
          return {
            scrollWidth: doc.scrollWidth,
            innerWidth: window.innerWidth,
            clientWidth: doc.clientWidth,
            small: buttons.filter((b) => b.h < 44 || b.w < 44 || b.clipped),
          };
        })()`);
        if (metrics.scrollWidth > metrics.innerWidth + 1 || metrics.scrollWidth > metrics.clientWidth + 1) {
          issues.push(`desborde horizontal en ${label} a 320px: ${JSON.stringify(metrics)}`);
        }
        if (metrics.small.length) issues.push(`objetivos pequeños/cortados en ${label} a 320px: ${JSON.stringify(metrics.small)}`);
        await cdp.send('Emulation.setDeviceMetricsOverride', { width: 360, height: 800, deviceScaleFactor: 1, mobile: true });
        await sleep(80);
      };

      // Default (no config) hides the row.
      await load('default');
      await waitH1('Hoy');
      await openSettings();
      const defaultHidden = await evaluate(`!Array.from(document.querySelectorAll('main button.nav-row')).some((b) => b.textContent.includes('Cuenta y nube'))`);
      if (!defaultHidden) issues.push('la fila Cuenta y nube aparece con available=false');

      // Consent: row order/subtitle, unchecked boxes, missing-box alerts, skip.
      await load('cloud');
      await waitH1('Hoy');
      await openSettings();
      await waitFor(`Array.from(document.querySelectorAll('main button.nav-row')).some((b) => b.textContent.includes('Cuenta y nube'))`, 3000);
      const cloudRow = await evaluate(`(() => {
        const rows = Array.from(document.querySelectorAll('main button.nav-row'));
        const i = rows.findIndex((r) => r.textContent.includes('Cuenta y nube'));
        const data = rows.findIndex((r) => r.textContent.includes('Tus datos'));
        return { i, data, text: rows[i]?.textContent.replace(/\\s+/g, ' ').trim() || '' };
      })()`);
      if (cloudRow.i < 0 || cloudRow.i >= cloudRow.data) issues.push(`fila Cuenta y nube mal ubicada: ${JSON.stringify(cloudRow)}`);
      if (!cloudRow.text.includes('Opcional · sin activar')) issues.push(`subtítulo inicial: ${cloudRow.text}`);
      await openCloudRow();
      await waitH1('Cuenta y nube');
      await check('S43 permiso');
      const consentInfo = await evaluate(`(() => {
        const boxes = Array.from(document.querySelectorAll('main input[type="checkbox"]')).map((c) => ({ checked: c.checked, label: c.closest('label')?.textContent.trim() || '' }));
        const text = document.querySelector('main')?.textContent.replace(/\\s+/g, ' ').trim() || '';
        return { boxes, text };
      })()`);
      if (consentInfo.boxes.length !== 3 || consentInfo.boxes.some((b) => b.checked)) {
        issues.push(`casillas de permiso inesperadas: ${JSON.stringify(consentInfo.boxes)}`);
      }
      for (const expected of [
        'Tengo 18 años o más.',
        'Autorizo guardar en la nube, cifrados, mis datos de comidas, medidas y ejercicio, que son datos de salud.',
        'Entiendo que si pierdo mi frase de 24 palabras nadie podrá recuperar lo que hay en la nube.',
        'En Supabase, en Fráncfort (Alemania). Entras con tu cuenta de Google.',
        'Nunca se suben tus claves de IA ni tus fotos.',
        'El servidor ve tu correo, tu dirección IP y datos técnicos como la fecha y el tamaño de cada cambio. Google puede incluir tu nombre y tu foto de perfil.',
        'Quién responde y tus derechos',
        'Santiago Aristizabal Henao, Calle 91c #84-97, Medellín, Colombia. Correo aioniqsas@gmail.com, teléfono 301 525 3814.',
        'Puedes conocer, corregir y borrar tus datos, pedir prueba de este permiso, retirarlo cuando quieras y quejarte ante la Superintendencia de Industria y Comercio.',
        'Leer la política de privacidad',
        'Tus comidas y medidas son datos sensibles: no estás obligado a autorizar que se guarden en la nube.',
        'Seguir sin cuenta',
        'Entrar con Google',
      ]) {
        if (!consentInfo.text.includes(expected)) issues.push(`falta texto de permiso: ${expected}`);
      }
      await evaluate(`document.querySelectorAll('main input[type="checkbox"]')[0].click()`);
      await sleep(60);
      await clickText('Leer la política de privacidad');
      await sleep(100);
      const policyCall = await evaluate(`(() => {
        const boxes = Array.from(document.querySelectorAll('main input[type="checkbox"]')).map((c) => c.checked);
        return {
          calls: (window.__cloudCalls || []).filter((c) => c.cmd === 'open_privacy_policy').length,
          boxes,
          alert: document.querySelector('main [role="alert"]')?.textContent || '',
        };
      })()`);
      if (policyCall.calls !== 1 || policyCall.alert) issues.push(`botón política: ${JSON.stringify(policyCall)}`);
      if (JSON.stringify(policyCall.boxes) !== JSON.stringify([true, false, false])) {
        issues.push(`las casillas no se conservaron al abrir la política: ${JSON.stringify(policyCall.boxes)}`);
      }
      await evaluate(`document.querySelectorAll('main input[type="checkbox"]')[0].click()`);
      await sleep(60);
      await clickText('Entrar con Google');
      await sleep(100);
      const missingFirst = await evaluate(`({ alert: document.querySelector('main [role="alert"]')?.textContent || '', calls: (window.__cloudCalls || []).filter((c) => c.cmd === 'cloud_sign_in').length })`);
      if (!missingFirst.alert.includes('18 años') || missingFirst.calls !== 0) {
        issues.push(`validación de casillas: ${JSON.stringify(missingFirst)}`);
      }
      const alertBox = await evaluate(`(() => {
        const alert = document.querySelector('main [role="alert"]');
        const range = document.createRange();
        range.selectNodeContents(alert);
        const text = range.getBoundingClientRect();
        const dock = document.querySelector('main .dock .btn').getBoundingClientRect();
        return { left: text.left, right: innerWidth - text.right, top: text.top, bottom: text.bottom, dock: dock.top };
      })()`);
      if (alertBox.left < 16 || alertBox.right < 16 || alertBox.top < 0 || alertBox.bottom > alertBox.dock) {
        issues.push(`el aviso del permiso queda tapado o pegado al borde: ${JSON.stringify(alertBox)}`);
      }
      await evaluate(`document.querySelectorAll('main input[type="checkbox"]')[0].click()`);
      await clickText('Entrar con Google');
      await sleep(80);
      const missingSecond = await evaluate(`document.querySelector('main [role="alert"]')?.textContent || ''`);
      if (!missingSecond.includes('datos de salud')) issues.push(`falta aviso segunda casilla: ${missingSecond}`);
      await evaluate(`document.querySelectorAll('main input[type="checkbox"]')[1].click()`);
      await clickText('Entrar con Google');
      await sleep(80);
      const missingThird = await evaluate(`document.querySelector('main [role="alert"]')?.textContent || ''`);
      if (!missingThird.includes('frase')) issues.push(`falta aviso tercera casilla: ${missingThird}`);
      if ((await evaluate(`(window.__cloudCalls || []).filter((c) => c.cmd === 'cloud_sign_in').length`)) !== 0) {
        issues.push('cloud_sign_in se llamó con casillas incompletas');
      }
      await overflowCheck('S43 permiso');
      await clickText('Seguir sin cuenta');
      await waitH1('Ajustes');

      // Privacy policy failure shows the cloud alert and keeps checkbox state.
      await load('cloud-policy-error');
      await waitH1('Hoy');
      await openSettings();
      await waitFor(`Array.from(document.querySelectorAll('main button.nav-row')).some((b) => b.textContent.includes('Cuenta y nube'))`, 3000);
      await openCloudRow();
      await waitH1('Cuenta y nube');
      await check('S43 permiso política error');
      await evaluate(`document.querySelectorAll('main input[type="checkbox"]')[1].click()`);
      await sleep(60);
      await clickText('Leer la política de privacidad');
      await sleep(120);
      const policyError = await evaluate(`({
        alert: document.querySelector('main [role="alert"]')?.textContent || '',
        boxes: Array.from(document.querySelectorAll('main input[type="checkbox"]')).map((c) => c.checked),
        calls: (window.__cloudCalls || []).filter((c) => c.cmd === 'open_privacy_policy').length,
      })`);
      if (!policyError.alert.includes('No pude abrir el navegador') || policyError.calls !== 1 || JSON.stringify(policyError.boxes) !== JSON.stringify([false, true, false])) {
        issues.push(`error de política: ${JSON.stringify(policyError)}`);
      }

      // Cancelled Google stays without error.
      await load('cloud-cancel');
      await waitH1('Hoy');
      await openSettings();
      await waitFor(`Array.from(document.querySelectorAll('main button.nav-row')).some((b) => b.textContent.includes('Cuenta y nube'))`, 3000);
      await openCloudRow();
      await waitH1('Cuenta y nube');
      await checkAllConsent();
      await clickText('Entrar con Google');
      await sleep(250);
      const cancelledView = await evaluate(`({ h1: document.querySelector('main h1')?.textContent || '', alert: document.querySelector('main [role="alert"]')?.textContent || '', flags: (window.__cloudCalls || []).find((c) => c.cmd === 'cloud_sign_in') || null })`);
      if (!cancelledView.h1.includes('Cuenta y nube') || cancelledView.alert || !cancelledView.flags || !cancelledView.flags.adult || !cancelledView.flags.health || !cancelledView.flags.phrase_loss) {
        issues.push(`cancelar Google no volvió limpio: ${JSON.stringify(cancelledView)}`);
      }

      // New account: consent -> phrase -> check -> active, privacy and tolerant inputs.
      await load('cloud');
      await waitH1('Hoy');
      await openSettings();
      await waitFor(`Array.from(document.querySelectorAll('main button.nav-row')).some((b) => b.textContent.includes('Cuenta y nube'))`, 3000);
      await openCloudRow();
      await waitH1('Cuenta y nube');
      await checkAllConsent();
      await clickText('Entrar con Google');
      await waitH1('Tu frase', 4000);
      await check('S43 frase');
      const phraseInfo = await evaluate(`(() => {
        const items = Array.from(document.querySelectorAll('main ol.phrase li')).map((li) => li.textContent.trim());
        const state = history.state === null ? '' : JSON.stringify(history.state);
        let storage = '';
        try { storage = JSON.stringify(Object.entries(localStorage)); } catch (_) {}
        return {
          count: items.length,
          first: items[0],
          last: items[items.length - 1],
          state,
          href: location.href,
          title: document.title,
          storage,
          hasCancel: (window.__cloudCalls || []).some((c) => c.cmd === 'cloud_cancel_setup'),
        };
      })()`);
      if (phraseInfo.count !== 24 || phraseInfo.first !== 'abeja' || phraseInfo.last !== 'árbol') {
        issues.push(`palabras mostradas inesperadas: ${JSON.stringify(phraseInfo)}`);
      }
      for (const secret of ['abeja', 'barco', 'jabon', 'jabón', 'arbol']) {
        if (phraseInfo.state.toLowerCase().includes(secret) || phraseInfo.href.toLowerCase().includes(secret) || phraseInfo.title.toLowerCase().includes(secret) || phraseInfo.storage.toLowerCase().includes(secret)) {
          issues.push(`la frase apareció fuera de memoria: ${secret} ${JSON.stringify(phraseInfo)}`);
        }
      }
      await overflowCheck('S43 frase');
      // Back from phrase asks confirmation with the safe option focused.
      await clickSelector('main button[aria-label="Volver"]');
      const phraseDialog = await expectDialog('S43 confirmar salir frase', '¿Salir de la configuración de la nube?', 'Seguir aquí', 'Sí, salir');
      if (!phraseDialog.text.includes('Tus datos de este teléfono no se tocan.')) issues.push(`texto confirmar salir frase: ${phraseDialog.text}`);
      if ((await activeElementText()) !== 'Seguir aquí') issues.push(`foco inicial no está en Seguir aquí: ${await activeElementText()}`);
      await pressEscape();
      await waitH1('Tu frase');
      const cancelAfterSafe = await evaluate(`(window.__cloudCalls || []).filter((c) => c.cmd === 'cloud_cancel_setup').length`);
      if (cancelAfterSafe !== 0) issues.push('Escape en diálogo llamó cloud_cancel_setup');
      await clickText('Ya la escribí');
      await waitH1('Comprueba tu frase');
      await check('S43 comprobar');
      const checkLabels = await evaluate(`Array.from(document.querySelectorAll('main .field label')).map((l) => l.textContent.trim())`);
      if (JSON.stringify(checkLabels) !== JSON.stringify(['Palabra 4', 'Palabra 11', 'Palabra 19'])) {
        issues.push(`posiciones de comprobación inesperadas: ${JSON.stringify(checkLabels)}`);
      }
      await clickText('Ver la frase');
      await waitH1('Tu frase');
      if ((await evaluate(`document.querySelectorAll('main ol.phrase li').length`)) !== 24) issues.push('no se pudo volver a ver la frase desde comprobar');
      await clickText('Ya la escribí');
      await waitH1('Comprueba tu frase');
      await fill('#w1', '1. DEDO');
      await fill('#w2', '  LÁPIZ ');
      await fill('#w3', ' Taza ');
      await clickText('Activar sincronización');
      await waitH1('Cuenta y nube', 4000);
      await waitFor(`document.body.textContent.includes('Sincronizar ahora')`, 3000);
      await check('S43 activa');
      const activeInfo = await evaluate(`(() => {
        const text = document.querySelector('main')?.textContent.replace(/\\s+/g, ' ').trim() || '';
        const create = (window.__cloudCalls || []).find((c) => c.cmd === 'cloud_create');
        return { text, create };
      })()`);
      for (const expected of ['Cuenta', 'correo@ejemplo.com', 'Estado', 'Al día', 'Última vez', 'Sincronizar ahora', 'Cerrar sesión', 'Borrar cuenta y nube']) {
        if (!activeInfo.text.includes(expected)) issues.push(`falta en pantalla activa: ${expected}`);
      }
      if (!activeInfo.create || JSON.stringify(activeInfo.create.answers) !== JSON.stringify(['dedo', 'lapiz', 'taza'])) {
        issues.push(`respuestas normalizadas inesperadas: ${JSON.stringify(activeInfo.create)}`);
      }
      await overflowCheck('S43 activa');
      // Back from active returns Settings and the flow screens are gone from history.
      await clickSelector('main button[aria-label="Volver"]');
      await waitH1('Ajustes');
      const stateAfterActive = await evaluate(`history.state === null ? '' : String(history.state)`);
      if (stateAfterActive !== 'hoy|ajustes') issues.push(`pila tras activar inesperada: ${stateAfterActive}`);
      await waitFor(`Array.from(document.querySelectorAll('main button.nav-row')).some((b) => b.textContent.includes('correo@ejemplo.com'))`, 3000);
      await browserBack();
      await waitH1('Hoy');

      // Leaving check asks confirmation and cancels setup.
      await load('cloud');
      await waitH1('Hoy');
      await openSettings();
      await waitFor(`Array.from(document.querySelectorAll('main button.nav-row')).some((b) => b.textContent.includes('Cuenta y nube'))`, 3000);
      await openCloudRow();
      await waitH1('Cuenta y nube');
      await checkAllConsent();
      await clickText('Entrar con Google');
      await waitH1('Tu frase', 4000);
      await clickText('Ya la escribí');
      await waitH1('Comprueba tu frase');
      await clickSelector('main button[aria-label="Volver"]');
      const checkDialog = await expectDialog('S43 confirmar salir comprobar', '¿Salir de la configuración de la nube?', 'Seguir aquí', 'Sí, salir');
      if (!checkDialog.text.includes('Tus datos de este teléfono no se tocan.')) issues.push(`texto confirmar salir comprobar: ${checkDialog.text}`);
      await clickText('Sí, salir');
      await waitH1('Cuenta y nube');
      await waitFor(`Array.from(document.querySelectorAll('main button')).some((b) => b.textContent.includes('Entrar con Google'))`, 3000);
      const leftCheck = await evaluate(`({ state: history.state === null ? '' : String(history.state), cancel: (window.__cloudCalls || []).filter((c) => c.cmd === 'cloud_cancel_setup').length, text: document.querySelector('main')?.textContent || '' })`);
      if (leftCheck.cancel !== 1 || leftCheck.state !== 'hoy|ajustes|nube' || leftCheck.text.includes('abeja')) {
        issues.push(`salir de comprobar dejó estado inesperado: ${JSON.stringify(leftCheck)}`);
      }

      // Existing account: write phrase, counter, tolerant input, confirmations and errors.
      await load('cloud-existing');
      await waitH1('Hoy');
      await openSettings();
      await waitFor(`Array.from(document.querySelectorAll('main button.nav-row')).some((b) => b.textContent.includes('Cuenta y nube'))`, 3000);
      await openCloudRow();
      await waitH1('Cuenta y nube');
      await checkAllConsent();
      await clickText('Entrar con Google');
      await waitH1('Escribe tu frase', 4000);
      await check('S43 escribir');
      const initialWrite = await evaluate(`({ status: document.querySelector('main p[role="status"]')?.textContent || '', disabled: Array.from(document.querySelectorAll('main button')).find((b) => b.textContent.trim() === 'Entrar')?.disabled })`);
      if (initialWrite.status !== '0 de 24 palabras' || initialWrite.disabled !== true) {
        issues.push(`estado inicial de escribir: ${JSON.stringify(initialWrite)}`);
      }
      await clickText('Perdí mi frase');
      const lostDialog = await expectDialog('S43 perder frase', '¿Perdiste tu frase?', 'Mejor no', 'Sí, borrar cuenta y nube');
      if (!lostDialog.text.includes('Se borra tu cuenta y todo lo que hay en la nube') || !lostDialog.text.includes('empieza de nuevo con lo de este teléfono')) {
        issues.push(`texto perder frase: ${lostDialog.text}`);
      }
      if ((await activeElementText()) !== 'Mejor no') issues.push(`foco inicial perder frase: ${await activeElementText()}`);
      await pressEscape();
      await waitH1('Escribe tu frase');
      await clickSelector('main button[aria-label="Volver"]');
      await expectDialog('S43 confirmar salir escribir', '¿Salir de la configuración de la nube?', 'Seguir aquí', 'Sí, salir');
      await pressEscape();
      await waitH1('Escribe tu frase');
      await fill('#fr', phraseInput);
      await waitFor(`document.querySelector('main p[role="status"]')?.textContent === '24 de 24 palabras'`, 2000);
      const readyWrite = await evaluate(`({ status: document.querySelector('main p[role="status"]')?.textContent || '', disabled: Array.from(document.querySelectorAll('main button')).find((b) => b.textContent.trim() === 'Entrar')?.disabled })`);
      if (readyWrite.status !== '24 de 24 palabras' || readyWrite.disabled !== false) issues.push(`frase completa no habilitó Entrar: ${JSON.stringify(readyWrite)}`);
      await overflowCheck('S43 escribir');
      await clickText('Entrar');
      await waitH1('Cuenta y nube', 4000);
      await waitFor(`document.body.textContent.includes('Sincronizar ahora')`, 3000);
      const enteredPhrase = await evaluate(`(window.__cloudCalls || []).find((c) => c.cmd === 'cloud_enter')?.phrase || ''`);
      if (enteredPhrase.split(' ').length !== 24 || !enteredPhrase.includes('jabon') || enteredPhrase.includes('.')) {
        issues.push(`frase enviada inesperada: ${enteredPhrase}`);
      }

      // Enter error stays on write with alert.
      await load('cloud-enter-error');
      await waitH1('Hoy');
      await openSettings();
      await waitFor(`Array.from(document.querySelectorAll('main button.nav-row')).some((b) => b.textContent.includes('Cuenta y nube'))`, 3000);
      await openCloudRow();
      await waitH1('Cuenta y nube');
      await checkAllConsent();
      await clickText('Entrar con Google');
      await waitH1('Escribe tu frase', 4000);
      await fill('#fr', phraseInput);
      await clickText('Entrar');
      await sleep(200);
      const enterErr = await evaluate(`({ h1: document.querySelector('main h1')?.textContent || '', alert: document.querySelector('main [role="alert"]')?.textContent || '', disabled: Array.from(document.querySelectorAll('main button')).find((b) => b.textContent.trim() === 'Entrar')?.disabled })`);
      if (!enterErr.h1.includes('Escribe tu frase') || !enterErr.alert.includes('La frase no coincide') || enterErr.disabled !== false) {
        issues.push(`error al entrar inesperado: ${JSON.stringify(enterErr)}`);
      }

      // Late enter answer after leaving the flow changes nothing.
      await load('cloud-enter-late');
      await waitH1('Hoy');
      await openSettings();
      await waitFor(`Array.from(document.querySelectorAll('main button.nav-row')).some((b) => b.textContent.includes('Cuenta y nube'))`, 3000);
      await openCloudRow();
      await waitH1('Cuenta y nube');
      await checkAllConsent();
      await clickText('Entrar con Google');
      await waitH1('Escribe tu frase', 4000);
      await fill('#fr', phraseInput);
      await clickText('Entrar');
      await sleep(100);
      await clickSelector('main button[aria-label="Volver"]');
      await expectDialog('S43 salir con respuesta tardía', '¿Salir de la configuración de la nube?', 'Seguir aquí', 'Sí, salir');
      await clickText('Sí, salir');
      await waitH1('Cuenta y nube');
      await sleep(1300);
      const lateEnter = await evaluate(`({ h1: document.querySelector('main h1')?.textContent || '', text: document.querySelector('main')?.textContent || '', state: history.state === null ? '' : String(history.state), cancel: (window.__cloudCalls || []).filter((c) => c.cmd === 'cloud_cancel_setup').length })`);
      if (!lateEnter.h1.includes('Cuenta y nube') || lateEnter.text.includes('Sincronizar ahora') || lateEnter.cancel !== 1 || lateEnter.state !== 'hoy|ajustes|nube') {
        issues.push(`respuesta tardía alteró la pantalla: ${JSON.stringify(lateEnter)}`);
      }

      // Signed out screen: shows what happened, direct Google entry with all flags true.
      await load('cloud-signedout');
      await waitH1('Hoy');
      await openSettings();
      await waitFor(`Array.from(document.querySelectorAll('main button.nav-row')).some((b) => b.textContent.includes('Vuelve a entrar'))`, 3000);
      await openCloudRow();
      await waitH1('Cuenta y nube');
      await waitFor(`document.body.textContent.includes('Entrar con Google')`, 3000);
      await check('S43 sin sesión');
      const signedOutText = await evaluate(`document.querySelector('main')?.textContent.replace(/\\s+/g, ' ').trim() || ''`);
      if (!signedOutText.includes('Tu sesión se cerró en este teléfono') || !signedOutText.includes('no se borró nada de la nube')) {
        issues.push(`estado signed_out sin explicación: ${signedOutText}`);
      }
      await overflowCheck('S43 sin sesión');
      await clickText('Entrar con Google');
      await waitH1('Cuenta y nube', 4000);
      await waitFor(`document.body.textContent.includes('Sincronizar ahora')`, 3000);
      const reenter = await evaluate(`(window.__cloudCalls || []).filter((c) => c.cmd === 'cloud_sign_in').pop() || null`);
      if (!reenter || !reenter.adult || !reenter.health || !reenter.phrase_loss) {
        issues.push(`reentrar no envió los tres permisos: ${JSON.stringify(reenter)}`);
      }
      await clickSelector('main button[aria-label="Volver"]');
      await waitH1('Ajustes');

      // Active linked: statuses, sync busy, foreground sync, sign out confirm and account deletion.
      await load('cloud-linked');
      await waitH1('Hoy');
      await openSettings();
      await waitFor(`Array.from(document.querySelectorAll('main button.nav-row')).some((b) => b.textContent.includes('correo@ejemplo.com'))`, 3000);
      await openCloudRow();
      await waitH1('Cuenta y nube');
      await waitFor(`document.body.textContent.includes('Sincronizar ahora')`, 3000);
      await check('S43 activa enlazada');
      const linkedInfo = await evaluate(`(() => {
        const text = document.querySelector('main')?.textContent.replace(/\\s+/g, ' ').trim() || '';
        const labels = Array.from(document.querySelectorAll('main .summary div')).map((d) => ({ dt: d.querySelector('dt')?.textContent, dd: d.querySelector('dd')?.textContent }));
        return { text, labels };
      })()`);
      if (JSON.stringify(linkedInfo.labels.map((x) => x.dt)) !== JSON.stringify(['Cuenta', 'Estado', 'Última vez']) ||
          linkedInfo.labels[0].dd !== 'correo@ejemplo.com' ||
          linkedInfo.labels[1].dd !== 'Al día' ||
          !/(hoy|ayer), \d{2}:\d{2}/.test(linkedInfo.labels[2].dd)) {
        issues.push(`resumen activo inesperado: ${JSON.stringify(linkedInfo.labels)}`);
      }
      if (linkedInfo.text.includes('No se pudo')) issues.push('nota de omitidos inesperada sin skipped');
      await overflowCheck('S43 activa enlazada');
      await clickText('Sincronizar ahora');
      await waitFor(`(window.__cloudCalls || []).filter((c) => c.cmd === 'cloud_sync_now').length >= 1`, 2500);
      await waitFor(`document.body.textContent.includes('Sincronizar ahora')`, 2500);
      const beforeVisibility = await evaluate(`(window.__cloudCalls || []).filter((c) => c.cmd === 'cloud_sync_now').length`);
      await evaluate(`document.dispatchEvent(new Event('visibilitychange')); true`);
      await waitFor(`(window.__cloudCalls || []).filter((c) => c.cmd === 'cloud_sync_now').length > ${beforeVisibility}`, 2500);
      // Sign out confirmation: Escape safe, then confirm.
      await clickText('Cerrar sesión');
      const signOutDialog = await expectDialog('S43 cerrar sesión', '¿Cerrar sesión?', 'Seguir conectado', 'Sí, cerrar sesión');
      if (!signOutDialog.text.includes('Tus datos del teléfono y de la nube se conservan')) issues.push(`texto cerrar sesión: ${signOutDialog.text}`);
      if ((await activeElementText()) !== 'Seguir conectado') issues.push(`foco cerrar sesión: ${await activeElementText()}`);
      await pressEscape();
      await waitFor(`document.body.textContent.includes('Sincronizar ahora')`, 2000);
      await clickText('Cerrar sesión');
      await expectDialog('S43 cerrar sesión 2', '¿Cerrar sesión?', 'Seguir conectado', 'Sí, cerrar sesión');
      await clickText('Sí, cerrar sesión');
      await waitH1('Ajustes', 4000);
      await waitFor(`Array.from(document.querySelectorAll('main button.nav-row')).some((b) => b.textContent.includes('Opcional · sin activar'))`, 3000);

      // Delete account confirmation, error stays linked, success returns to settings.
      await load('cloud-delete');
      await waitH1('Hoy');
      await openSettings();
      await waitFor(`Array.from(document.querySelectorAll('main button.nav-row')).some((b) => b.textContent.includes('Cuenta y nube'))`, 3000);
      await openCloudRow();
      await waitH1('Cuenta y nube');
      await waitFor(`document.body.textContent.includes('Sincronizar ahora')`, 3000);
      await clickText('Borrar cuenta y nube');
      const deleteDialog = await expectDialog('S43 borrar cuenta y nube', '¿Borrar cuenta y nube?', 'Mejor no', 'Sí, borrar cuenta y nube');
      if (!deleteDialog.text.includes('Se borra tu cuenta y todo lo que hay en la nube. Los datos de este teléfono no se tocan.')) {
        issues.push(`texto borrar cuenta: ${deleteDialog.text}`);
      }
      if ((await activeElementText()) !== 'Mejor no') issues.push(`foco borrar cuenta: ${await activeElementText()}`);
      await pressEscape();
      await waitFor(`document.body.textContent.includes('Sincronizar ahora')`, 2000);
      await clickText('Borrar cuenta y nube');
      await expectDialog('S43 borrar cuenta y nube 2', '¿Borrar cuenta y nube?', 'Mejor no', 'Sí, borrar cuenta y nube');
      await clickText('Sí, borrar cuenta y nube');
      await waitH1('Ajustes', 4000);
      await waitFor(`Array.from(document.querySelectorAll('main button.nav-row')).some((b) => b.textContent.includes('Opcional · sin activar'))`, 3000);

      await load('cloud-delete-error');
      await waitH1('Hoy');
      await openSettings();
      await waitFor(`Array.from(document.querySelectorAll('main button.nav-row')).some((b) => b.textContent.includes('Cuenta y nube'))`, 3000);
      await openCloudRow();
      await waitH1('Cuenta y nube');
      await waitFor(`document.body.textContent.includes('Sincronizar ahora')`, 3000);
      await clickText('Borrar cuenta y nube');
      await expectDialog('S43 borrar cuenta error', '¿Borrar cuenta y nube?', 'Mejor no', 'Sí, borrar cuenta y nube');
      await clickText('Sí, borrar cuenta y nube');
      await waitFor(`(document.querySelector('main [role="alert"]')?.textContent || '').includes('No se pudo borrar la cuenta')`, 3000);
      const deleteErr = await evaluate(`({ still: document.body.textContent.includes('Sincronizar ahora'), alert: document.querySelector('main [role="alert"]')?.textContent || '' })`);
      if (!deleteErr.still || !deleteErr.alert.includes('No se pudo borrar la cuenta')) {
        issues.push(`error al borrar no conservó el vínculo: ${JSON.stringify(deleteErr)}`);
      }

      // Status variants: syncing, offline, backend error, skipped note.
      for (const [scenario, expectedStatus] of [
        ['cloud-syncing', 'Sincronizando…'],
        ['cloud-offline', 'Sin conexión'],
        ['cloud-backend-error', 'El servidor no respondió. Inténtalo más tarde.'],
      ]) {
        await load(scenario);
        await waitH1('Hoy');
        await openSettings();
        await waitFor(`Array.from(document.querySelectorAll('main button.nav-row')).some((b) => b.textContent.includes('Cuenta y nube'))`, 3000);
        await openCloudRow();
        await waitH1('Cuenta y nube');
        await waitFor(`document.body.textContent.includes('Sincronizar ahora')`, 3000);
        const estado = await evaluate(`Array.from(document.querySelectorAll('main .summary div')).find((d) => d.querySelector('dt')?.textContent === 'Estado')?.querySelector('dd')?.textContent || ''`);
        if (estado !== expectedStatus) issues.push(`estado ${scenario}: "${estado}" != "${expectedStatus}"`);
      }
      await load('cloud-skipped');
      await waitH1('Hoy');
      await openSettings();
      await waitFor(`Array.from(document.querySelectorAll('main button.nav-row')).some((b) => b.textContent.includes('Cuenta y nube'))`, 3000);
      await openCloudRow();
      await waitH1('Cuenta y nube');
      await waitFor(`document.body.textContent.includes('Sincronizar ahora')`, 3000);
      const skippedText = await evaluate(`document.querySelector('main')?.textContent.replace(/\\s+/g, ' ').trim() || ''`);
      if (!skippedText.includes('No se pudieron sincronizar 4 registros; se reintentará.')) {
        issues.push(`falta nota de registros omitidos: ${skippedText}`);
      }

      // cloud-changed: reload read-only visible screen only, never a form, then status refresh.
      await load('cloud-linked');
      await waitH1('Hoy');
      await waitFor(`window.__loadTodayCalls >= 1`, 3000);
      const loadsBeforeEvent = await evaluate(`window.__loadTodayCalls || 0`);
      await evaluate(`window.__emitTauri('cloud-changed', { data_changed: true }); true`);
      await waitFor(`(window.__loadTodayCalls || 0) > ${loadsBeforeEvent}`, 3000);
      await openSettings();
      await evaluate(`(() => {
        const select = document.querySelector('#provider');
        select.value = 'openai';
        select.dispatchEvent(new Event('change', { bubbles: true }));
        return true;
      })()`);
      await sleep(100);
      const loadsBeforeSettingsEvent = await evaluate(`window.__loadTodayCalls || 0`);
      await evaluate(`window.__emitTauri('cloud-changed', { data_changed: true }); true`);
      await sleep(350);
      const settingsAfterEvent = await evaluate(`({ loads: window.__loadTodayCalls || 0, provider: document.querySelector('#provider')?.value || '' })`);
      if (settingsAfterEvent.loads !== loadsBeforeSettingsEvent || settingsAfterEvent.provider !== 'openai') {
        issues.push(`cloud-changed tocó Ajustes con formulario: ${JSON.stringify(settingsAfterEvent)}`);
      }

      // S43 (k): linked Tus datos intro and restore/replace dialogs mention the cloud.
      await load('cloud-linked');
      await waitH1('Hoy');
      await openSettings();
      await waitFor(`Array.from(document.querySelectorAll('main button.nav-row')).some((b) => b.textContent.includes('Tus datos'))`, 3000);
      await evaluate(`(() => { const b = Array.from(document.querySelectorAll('main button.nav-row')).find((x) => x.textContent.includes('Tus datos')); b.click(); return true; })()`);
      await waitH1('Tus datos');
      const datosIntro = await evaluate(`document.querySelector('main .data-intro')?.textContent || ''`);
      if (!datosIntro.includes('también en la nube') || datosIntro.includes('Todo vive en este teléfono.')) {
        issues.push(`intro de Tus datos enlazado incorrecta: ${datosIntro}`);
      }
      await clickText('Restaurar copia de seguridad');
      const restoreLinked = await expectDialog('S43 restaurar enlazada', '¿Restaurar la copia de seguridad?', 'Mejor no', 'Sí, restaurar');
      if (!restoreLinked.text.includes('También cambiará en la nube y en tus otros teléfonos.')) {
        issues.push(`diálogo restaurar sin aviso de nube: ${restoreLinked.text}`);
      }
      await pressEscape();
      await clickText('Importar archivo');
      await waitH1('Importar', 4000);
      await waitFor(`document.body.textContent.includes('Reemplazar todo')`, 3000);
      await clickText('Reemplazar todo');
      const replaceLinked = await expectDialog('S43 reemplazar enlazada', '¿Reemplazar todo lo que tienes?', 'Mejor fusionar', 'Sí, reemplazar');
      if (!replaceLinked.text.includes('También cambiará en la nube y en tus otros teléfonos.')) {
        issues.push(`diálogo reemplazar sin aviso de nube: ${replaceLinked.text}`);
      }
      await pressEscape();

      // Long email at 360 and 320 px.
      await load('cloud-linked-long');
      await waitH1('Hoy');
      await openSettings();
      await waitFor(`Array.from(document.querySelectorAll('main button.nav-row')).some((b) => b.textContent.includes('subdominio-ejemplo-muy-largo'))`, 3000);
      await openCloudRow();
      await waitH1('Cuenta y nube');
      await waitFor(`document.body.textContent.includes('Sincronizar ahora')`, 3000);
      await check('S43 activa correo largo');
      await overflowCheck('S43 activa correo largo');

      if (issues.length) {
        failures.push({ name: 'S43 cuenta y nube', issues });
        console.log(`FAIL S43 cuenta y nube\n     - ${issues.join('\n     - ')}`);
      } else {
        console.log('OK   S43 cuenta y nube  permiso, frase, comprobar, escribir, activa, estados, confirmaciones y nube');
      }
    }

    // ---------- S45: IA gratis de sôma y S46 Hoy sin plan ----------
    {
      const issues = [];
      const activeElementText = async () =>
        evaluate(`document.activeElement?.textContent?.replace(/\\s+/g, ' ').trim() || ''`);
      const pressEscape = async () => {
        await evaluate(`document.querySelector('[role="alertdialog"]')?.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true })); true`);
        await waitFor(`!document.querySelector('[role="alertdialog"]')`, 2000);
      };
      const overflowCheck = async (label) => {
        await cdp.send('Emulation.setDeviceMetricsOverride', { width: 320, height: 800, deviceScaleFactor: 2, mobile: true });
        await sleep(120);
        const metrics = await evaluate(`(() => {
          const doc = document.documentElement;
          const buttons = Array.from(document.querySelectorAll('main button, main a[href]')).filter((b) => !b.closest('[aria-hidden="true"]')).map((b) => {
            const r = b.getBoundingClientRect();
            return { text: (b.getAttribute('aria-label') || b.textContent || '').replace(/\\s+/g, ' ').trim(), w: Math.round(r.width), h: Math.round(r.height), clipped: b.scrollWidth > b.clientWidth + 1 };
          });
          return {
            scrollWidth: doc.scrollWidth,
            innerWidth: window.innerWidth,
            clientWidth: doc.clientWidth,
            small: buttons.filter((b) => b.h < 44 || b.w < 44 || b.clipped),
          };
        })()`);
        if (metrics.scrollWidth > metrics.innerWidth + 1 || metrics.scrollWidth > metrics.clientWidth + 1) {
          issues.push(`desborde horizontal en ${label} a 320px: ${JSON.stringify(metrics)}`);
        }
        if (metrics.small.length) issues.push(`objetivos pequeños/cortados en ${label} a 320px: ${JSON.stringify(metrics.small)}`);
        await cdp.send('Emulation.setDeviceMetricsOverride', { width: 360, height: 800, deviceScaleFactor: 1, mobile: true });
        await sleep(80);
      };
      const checkAllFreeConsent = async () => {
        await evaluate(`(() => {
          for (const c of document.querySelectorAll('main input[type="checkbox"]')) {
            if (!c.checked) c.click();
          }
          return true;
        })()`);
        await sleep(60);
      };

      // Hoy sin IA configurada y con IA gratis disponible.
      await load('free-ai-inactive');
      await waitH1('Hoy');
      await check('Hoy inactive');
      const inactiveToday = await evaluate(`(() => {
        const text = document.querySelector('main')?.textContent.replace(/\\s+/g, ' ').trim() || '';
        const buttons = Array.from(document.querySelectorAll('main button')).map((b) => b.textContent.replace(/\\s+/g, ' ').trim());
        return { text, buttons };
      })()`);
      for (const expected of [
        'Activa la IA gratis',
        'Toma una foto y sôma calcula las calorías. Solo necesitas tu cuenta de Google.',
        'Activar IA gratis',
        'Usar mi propia clave',
      ]) {
        if (!inactiveToday.text.includes(expected)) issues.push(`falta en Hoy inactive: ${expected}`);
      }
      if (!inactiveToday.buttons.includes('Activar IA gratis') || !inactiveToday.buttons.includes('Usar mi propia clave')) {
        issues.push(`botones de Hoy inactive: ${JSON.stringify(inactiveToday.buttons)}`);
      }

      await clickText('Activar IA gratis');
      await waitH1('IA gratis de sôma');
      await check('ia-gratis');
      const iaConsent = await evaluate(`(() => {
        const boxes = Array.from(document.querySelectorAll('main input[type="checkbox"]')).map((c) => ({ checked: c.checked, label: c.closest('label')?.textContent.trim() || '' }));
        const text = document.querySelector('main')?.textContent.replace(/\\s+/g, ' ').trim() || '';
        const buttons = Array.from(document.querySelectorAll('main button')).map((b) => b.textContent.replace(/\\s+/g, ' ').trim());
        return { boxes, text, buttons };
      })()`);
      if (iaConsent.boxes.length !== 2 || iaConsent.boxes.some((b) => b.checked)) {
        issues.push(`casillas de IA gratis inesperadas: ${JSON.stringify(iaConsent.boxes)}`);
      }
      for (const expected of [
        'IA gratis de sôma',
        'Toma una foto o escribe lo que comiste y la IA calcula las calorías. Es gratis y no tienes que configurar nada.',
        'Qué se envía',
        'Las fotos y los textos que pides analizar. Si generas una rutina, también tu rango de edad, nivel de actividad, meta y preferencias.',
        'Pasan por nuestro servidor y van a Gemini, de Google. Pueden procesarse en Estados Unidos u otros países.',
        'Usamos el plan gratis de Gemini: Google puede guardar, leer y usar lo que envías para mejorar sus productos, también con revisores humanos. Nosotros no lo guardamos.',
        'No envíes fotos con personas, documentos ni nada que no quieras compartir.',
        'Qué guardamos',
        'Tu correo de Google, este permiso y cuántos análisis haces al día. Google puede incluir tu nombre y tu foto de perfil.',
        'Hay un límite de análisis por día. Puedes desactivarla y borrar esto en Ajustes.',
        'Quién responde y tus derechos',
        'Santiago Aristizabal Henao, Calle 91c #84-97, Medellín, Colombia. Correo aioniqsas@gmail.com, teléfono 301 525 3814.',
        'Puedes conocer, corregir y borrar tus datos, pedir prueba de este permiso, retirarlo cuando quieras y quejarte ante la Superintendencia de Industria y Comercio.',
        'Leer la política de privacidad',
        'Tu permiso',
        'Lo que comes y tus medidas son datos sensibles: no estás obligado a autorizar su envío. También puedes usar tu propia clave de IA.',
        'Tengo 18 años o más.',
        'Autorizo enviar a Google lo que pida analizar, que puede incluir datos de salud, y entiendo que Google puede leerlo y usarlo.',
      ]) {
        if (!iaConsent.text.includes(expected)) issues.push(`falta texto de IA gratis: ${expected}`);
      }
      if (!iaConsent.buttons.includes('Ahora no') || !iaConsent.buttons.includes('Activar con Google')) {
        issues.push(`botones de ia-gratis: ${JSON.stringify(iaConsent.buttons)}`);
      }
      await overflowCheck('ia-gratis');

      await clickText('Activar con Google');
      await sleep(100);
      const missingFirstFree = await evaluate(`({ alert: document.querySelector('main [role="alert"]')?.textContent || '', calls: (window.__freeAiCalls || []).filter((c) => c.cmd === 'free_ai_activate').length })`);
      if (!missingFirstFree.alert.includes('18 años') || missingFirstFree.calls !== 0) {
        issues.push(`validación casillas IA gratis: ${JSON.stringify(missingFirstFree)}`);
      }
      await evaluate(`document.querySelectorAll('main input[type="checkbox"]')[0].click()`);
      await sleep(60);
      await clickText('Activar con Google');
      await sleep(80);
      const missingSecondFree = await evaluate(`document.querySelector('main [role="alert"]')?.textContent || ''`);
      if (!missingSecondFree.includes('autorizas enviar a Google')) issues.push(`falta aviso segunda casilla IA gratis: ${missingSecondFree}`);
      if ((await evaluate(`(window.__freeAiCalls || []).filter((c) => c.cmd === 'free_ai_activate').length`)) !== 0) {
        issues.push('free_ai_activate se llamó con casillas incompletas');
      }
      await clickText('Leer la política de privacidad');
      await sleep(100);
      const freePolicy = await evaluate(`({ calls: (window.__cloudCalls || []).filter((c) => c.cmd === 'open_privacy_policy').length, boxes: Array.from(document.querySelectorAll('main input[type="checkbox"]')).map((c) => c.checked) })`);
      if (freePolicy.calls !== 1 || JSON.stringify(freePolicy.boxes) !== JSON.stringify([true, false])) {
        issues.push(`política en ia-gratis: ${JSON.stringify(freePolicy)}`);
      }
      await clickText('Ahora no');
      await waitH1('Hoy');
      if (!(await evaluate(`document.querySelector('main')?.textContent.includes('Activa la IA gratis')`))) {
        issues.push('Ahora no salió de ia-gratis o activó algo');
      }

      // Activar desde Hoy y volver actualizado sin reiniciar.
      await clickText('Activar IA gratis');
      await waitH1('IA gratis de sôma');
      await checkAllFreeConsent();
      await clickText('Activar con Google');
      await waitH1('Hoy', 4000);
      await waitFor(`!document.querySelector('main')?.textContent.includes('Activa la IA gratis')`, 3000);
      const activatedCalls = await evaluate(`(window.__freeAiCalls || []).filter((c) => c.cmd === 'free_ai_activate')`);
      if (!activatedCalls.length || !activatedCalls[0].adult || !activatedCalls[0].health) {
        issues.push(`free_ai_activate flags: ${JSON.stringify(activatedCalls)}`);
      }
      await check('Hoy activada');

      // Ajustes inactiva -> activar -> activa -> desactivar con S17.
      await load('free-ai-inactive');
      await waitH1('Hoy');
      await openSettings();
      await waitFor(`document.querySelector('#provider')?.value === 'soma'`, 3000);
      await check('Ajustes inactive');
      const settingsInactive = await evaluate(`(() => {
        const text = document.querySelector('main')?.textContent.replace(/\\s+/g, ' ').trim() || '';
        return {
          provider: document.querySelector('#provider')?.value || '',
          options: Array.from(document.querySelector('#provider')?.options || []).map((o) => o.textContent.trim()),
          key: !!document.querySelector('#key'),
          model: !!document.querySelector('#model'),
          webResearch: !!document.querySelector('button[role="switch"][aria-labelledby="web-research-sw-l"]'),
          text,
        };
      })()`);
      if (settingsInactive.provider !== 'soma' || !settingsInactive.options.includes('IA gratis de sôma')) {
        issues.push(`proveedor IA gratis en Ajustes: ${JSON.stringify(settingsInactive)}`);
      }
      if (settingsInactive.key || settingsInactive.model || settingsInactive.webResearch) {
        issues.push(`Ajustes IA gratis mostró campo de clave/modelo/búsqueda: ${JSON.stringify(settingsInactive)}`);
      }
      if (!settingsInactive.text.includes('Activar IA gratis') || !settingsInactive.text.includes('La IA gratis no está activada en este teléfono.')) {
        issues.push(`texto Ajustes inactiva: ${settingsInactive.text}`);
      }
      await clickText('Activar IA gratis');
      await waitH1('IA gratis de sôma');
      await checkAllFreeConsent();
      await clickText('Activar con Google');
      await waitH1('Ajustes', 4000);
      await waitFor(`document.querySelector('main')?.textContent.includes('Activa en este teléfono')`, 3000);
      await check('Ajustes active');
      const settingsActive = await evaluate(`(() => {
        const text = document.querySelector('main')?.textContent.replace(/\\s+/g, ' ').trim() || '';
        return { text, key: !!document.querySelector('#key'), model: !!document.querySelector('#model'), desactivar: Array.from(document.querySelectorAll('main button')).some((b) => b.textContent.trim() === 'Desactivar') };
      })()`);
      if (!settingsActive.text.includes('Activa en este teléfono') || !settingsActive.desactivar) {
        issues.push(`Ajustes activa: ${JSON.stringify(settingsActive)}`);
      }
      if (settingsActive.key || settingsActive.model) issues.push('Ajustes activa mostró clave o modelo');
      await clickText('Desactivar');
      const deactivateDialog = await expectDialog('S45 desactivar IA gratis', '¿Desactivar la IA gratis?', 'Conservar', 'Sí, desactivar');
      if (!deactivateDialog.text.includes('Se borra tu permiso')) issues.push(`texto desactivar: ${deactivateDialog.text}`);
      if ((await activeElementText()) !== 'Conservar') issues.push(`foco desactivar: ${await activeElementText()}`);
      await pressEscape();
      await waitFor(`document.querySelector('main')?.textContent.includes('Activa en este teléfono')`, 2000);
      await clickText('Desactivar');
      await expectDialog('S45 desactivar IA gratis 2', '¿Desactivar la IA gratis?', 'Conservar', 'Sí, desactivar');
      await clickText('Sí, desactivar');
      await waitFor(`document.querySelector('main')?.textContent.includes('La IA gratis no está activada')`, 3000);
      if (!(await evaluate(`Array.from(document.querySelectorAll('main button')).some((b) => b.textContent.trim() === 'Activar IA gratis')`))) {
        issues.push('no volvió a inactiva tras desactivar');
      }

      // Error al desactivar: se avisa y no se finge.
      await load('free-ai-deactivate-error');
      await waitH1('Hoy');
      await openSettings();
      await waitFor(`document.querySelector('main')?.textContent.includes('Activa en este teléfono')`, 3000);
      await clickText('Desactivar');
      await expectDialog('S45 desactivar IA gratis error', '¿Desactivar la IA gratis?', 'Conservar', 'Sí, desactivar');
      await clickText('Sí, desactivar');
      await waitFor(`(document.querySelector('main [role="alert"]')?.textContent || '').includes('No pude desactivar')`, 3000);
      const deactivateErr = await evaluate(`({ active: document.querySelector('main')?.textContent.includes('Activa en este teléfono'), alert: document.querySelector('main [role="alert"]')?.textContent || '' })`);
      if (!deactivateErr.active || !deactivateErr.alert.includes('No pude desactivar')) {
        issues.push(`error al desactivar conservó estado activo: ${JSON.stringify(deactivateErr)}`);
      }

      // S46: Hoy sin plan con comidas (normal y excedido).
      await load('sin-plan');
      await waitH1('Hoy');
      await check('Hoy sin plan con comidas');
      const noPlan = await evaluate(`(() => {
        const text = document.querySelector('main')?.textContent.replace(/\\s+/g, ' ').trim() || '';
        const figure = document.querySelector('main .balance .figure')?.textContent.replace(/\\s+/g, ' ').trim() || '';
        return { text, figure, rows: document.querySelectorAll('main .ledger .line').length };
      })()`);
      if (noPlan.figure !== '1.135kcal' || noPlan.rows !== 2) {
        issues.push(`Hoy sin plan normal: ${JSON.stringify(noPlan)}`);
      }
      for (const expected of ['Te quedan hoy', 'Llevas 865 de 2.000 kcal', 'Crea tu plan personalizado', 'Crear mi plan']) {
        if (!noPlan.text.includes(expected)) issues.push(`falta en Hoy sin plan: ${expected}`);
      }
      await load('sin-plan-excedido');
      await waitH1('Hoy');
      await check('Hoy sin plan excedido');
      const noPlanOver = await evaluate(`(() => {
        const text = document.querySelector('main')?.textContent.replace(/\\s+/g, ' ').trim() || '';
        const figure = document.querySelector('main .balance .figure')?.textContent.replace(/\\s+/g, ' ').trim() || '';
        return { text, figure, rows: document.querySelectorAll('main .ledger .line').length };
      })()`);
      if (noPlanOver.figure !== '500kcal' || noPlanOver.rows !== 2) {
        issues.push(`Hoy sin plan excedido: ${JSON.stringify(noPlanOver)}`);
      }
      for (const expected of ['Pasaste tu meta por', 'Llevas 2.500 de 2.000 kcal', 'Crea tu plan personalizado', 'Crear mi plan']) {
        if (!noPlanOver.text.includes(expected)) issues.push(`falta en Hoy sin plan excedido: ${expected}`);
      }

      if (issues.length) {
        failures.push({ name: 'S45 IA gratis y S46 sin plan', issues });
        console.log(`FAIL S45 IA gratis y S46 sin plan\n     - ${issues.join('\n     - ')}`);
      } else {
        console.log('OK   S45 IA gratis y S46 sin plan  ia-gratis, Hoy/Ajustes activa e inactiva, desactivar y Hoy sin plan con comidas');
      }
    }

    // ---------- S48: cerrada sin derecho: no se ofrece en Hoy ni Ajustes ----------
    {
      const issues = [];
      await load('free-ai-closed');
      await waitH1('Hoy');
      const closedToday = await evaluate(`(() => ({
        text: document.querySelector('main')?.textContent.replace(/\\s+/g, ' ').trim() || '',
        buttons: Array.from(document.querySelectorAll('main button')).map((b) => b.textContent.replace(/\\s+/g, ' ').trim()),
      }))()`);
      if (closedToday.text.includes('IA gratis')) issues.push(`Hoy cerrada ofrece IA gratis: ${closedToday.text}`);
      if (!closedToday.text.includes('Falta tu clave de Gemini')) issues.push(`Hoy cerrada sin aviso de clave propia: ${closedToday.text}`);
      if (closedToday.buttons.includes('Activar IA gratis')) issues.push(`Hoy cerrada ofrece botón de activar: ${JSON.stringify(closedToday.buttons)}`);
      await check('Hoy IA gratis cerrada');
      await openSettings();
      await waitFor(`!!document.querySelector('#provider')`, 3000);
      const closedSettings = await evaluate(`(() => ({
        text: document.querySelector('main')?.textContent.replace(/\\s+/g, ' ').trim() || '',
        provider: document.querySelector('#provider')?.value || '',
        options: Array.from(document.querySelector('#provider')?.options || []).map((o) => o.textContent.trim()),
      }))()`);
      if (closedSettings.text.includes('IA gratis')) issues.push(`Ajustes cerrada muestra IA gratis: ${closedSettings.text}`);
      if (closedSettings.provider === 'soma' || closedSettings.options.some((o) => o.includes('IA gratis'))) {
        issues.push(`Ajustes cerrada lista IA gratis: ${JSON.stringify(closedSettings)}`);
      }
      if (issues.length) {
        failures.push({ name: 'S48 IA gratis cerrada', issues });
        console.log(`FAIL S48 IA gratis cerrada\n     - ${issues.join('\n     - ')}`);
      } else {
        console.log('OK   S48 IA gratis cerrada  Hoy con aviso de clave propia y Ajustes sin IA gratis');
      }
    }

    // ---------- S49: tutorial de primera vez ----------
    {
      const issues = [];
      const tutorialCalls = () => evaluate(`window.__tutorialCalls || []`);
      const assertTargets = async (label) => {
        const small = await evaluate(`(() => {
          const els = Array.from(document.querySelectorAll('main button, main a[href], main [role="button"]'));
          return els.filter((el) => {
            const r = el.getBoundingClientRect();
            return r.width > 0 && r.height > 0 && (r.width < 47.5 || r.height < 47.5);
          }).map((el) => ({
            text: (el.getAttribute('aria-label') || el.textContent || '').replace(/\\s+/g, ' ').trim(),
            w: Math.round(el.getBoundingClientRect().width),
            h: Math.round(el.getBoundingClientRect().height),
          }));
        })()`);
        if (small.length) issues.push(`${label}: objetivos táctiles <48px ${JSON.stringify(small)}`);
        const field = await evaluate(`(() => {
          const input = document.querySelector('#tutorial-key');
          if (!input) return null;
          const r = input.closest('.input')?.getBoundingClientRect();
          return r ? { w: Math.round(r.width), h: Math.round(r.height) } : null;
        })()`);
        if (field && (field.w < 47.5 || field.h < 47.5)) {
          issues.push(`${label}: campo clave <48px ${JSON.stringify(field)}`);
        }
      };
      const assertHeadingFocus = async (label, expected) => {
        const state = await evaluate(`(() => {
          const h = document.querySelector('main h1');
          return { text: h?.textContent?.trim() || '', focused: document.activeElement === h };
        })()`);
        if (!state.text.includes(expected) || !state.focused) {
          issues.push(`${label}: título/foco ${JSON.stringify(state)}`);
        }
      };
      const assertNoSettingsWrite = async (label) => {
        const state = await evaluate(`({
          saves: (window.__settingsCalls || []).length,
          deleted: (window.__deletedAiKeys || []).length,
          check: (window.__tutorialCalls || []).filter((c) => c.cmd === 'tutorial_check_key').length,
          saveKey: (window.__tutorialCalls || []).filter((c) => c.cmd === 'tutorial_save_key').length,
        })`);
        if (state.saves || state.deleted || state.check || state.saveKey) {
          issues.push(`${label}: tocó clave/proveedor ${JSON.stringify(state)}`);
        }
      };

      // Fresh open: never shows Hoy first, all four steps, exact copy, one request on double tap.
      await load('tutorial');
      await waitH1('Tómale foto a tu plato');
      await check('S49 Tutorial 1');
      await assertHeadingFocus('Tutorial 1', 'Tómale foto a tu plato');
      await assertTargets('Tutorial 1');
      const t1 = await evaluate(`({
        count: document.querySelector('.tutorial-count')?.textContent.trim() || '',
        text: document.querySelector('main')?.textContent.replace(/\\s+/g, ' ').trim() || '',
        img: document.querySelector('.tutorial-example img')?.getAttribute('src') || '',
        alt: document.querySelector('.tutorial-example img')?.getAttribute('alt'),
        rows: document.querySelectorAll('.tutorial-example li').length,
        sawHoy: window.__sawHoyBeforeTutorial === true,
        state: history.state === null ? '' : String(history.state),
      })`);
      for (const expected of [
        'Paso 1 de 4',
        'Tómale foto a tu plato',
        'sôma reconoce lo que hay y calcula las calorías. Tú revisas, corriges si hace falta y guardas.',
        'Ejemplo',
        'Arroz blanco, 150 g', '195 kcal',
        'Pollo a la plancha, 120 g', '198 kcal',
        'Ensalada, 80 g', '20 kcal',
        'Jugo de mora, 200 ml', '90 kcal',
        'Siguiente', 'Saltar',
      ]) {
        if (!t1.text.includes(expected)) issues.push(`Tutorial 1 falta: ${expected}`);
      }
      if (t1.count !== 'Paso 1 de 4') issues.push(`Tutorial 1 contador: ${t1.count}`);
      if (t1.img !== 'img/almuerzo.svg' || t1.alt !== '' || t1.rows !== 4) {
        issues.push(`Tutorial 1 ejemplo: ${JSON.stringify(t1)}`);
      }
      if (t1.sawHoy) issues.push('Tutorial: Hoy apareció antes del tutorial en primera apertura');
      if (!t1.state.includes('tutorial-1')) issues.push(`Tutorial 1 historial: ${t1.state}`);

      await clickText('Siguiente');
      await waitH1('Cuatro formas de anotar');
      await check('S49 Tutorial 2');
      await assertHeadingFocus('Tutorial 2', 'Cuatro formas de anotar');
      await assertTargets('Tutorial 2');
      const t2 = await evaluate(`({
        count: document.querySelector('.tutorial-count')?.textContent.trim() || '',
        text: document.querySelector('main')?.textContent.replace(/\\s+/g, ' ').trim() || '',
        ways: document.querySelectorAll('.tutorial-ways li').length,
      })`);
      for (const expected of [
        'Paso 2 de 4',
        'Cuatro formas de anotar',
        'Están siempre abajo, en la pantalla de inicio.',
        'Tomar foto', 'Con el plato servido, desde arriba.',
        'Elegir de la galería', 'Si ya tomaste la foto antes.',
        'Escribir o dictar', 'Por ejemplo: «dos arepas con queso».',
        'Escanear el código de barras', 'Para productos empacados, incluso sin clave de IA.',
      ]) {
        if (!t2.text.includes(expected)) issues.push(`Tutorial 2 falta: ${expected}`);
      }
      if (t2.count !== 'Paso 2 de 4' || t2.ways !== 4) issues.push(`Tutorial 2: ${JSON.stringify(t2)}`);

      await clickText('Siguiente');
      await waitH1('Consigue tu clave gratis');
      await check('S49 Tutorial 3');
      await assertHeadingFocus('Tutorial 3', 'Consigue tu clave gratis');
      await assertTargets('Tutorial 3');
      const t3 = await evaluate(`({
        count: document.querySelector('.tutorial-count')?.textContent.trim() || '',
        text: document.querySelector('main')?.textContent.replace(/\\s+/g, ' ').trim() || '',
        steps: document.querySelectorAll('.tutorial-steps li').length,
        label: document.querySelector('label[for="tutorial-key"]')?.textContent.trim() || '',
        placeholder: document.querySelector('#tutorial-key')?.getAttribute('placeholder') || '',
        type: document.querySelector('#tutorial-key')?.getAttribute('type') || '',
      })`);
      for (const expected of [
        'Paso 3 de 4',
        'Consigue tu clave gratis',
        'Es como una contraseña que le permite a sôma usar la IA de Google. Se hace una sola vez.',
        'Abre la página de Google',
        'Entra con tu cuenta de Google y acepta las condiciones. Debes tener 18 años o más.',
        'Abrir Google AI Studio',
        'Copia la clave',
        'Si ya aparece una, cópiala. Si no, toca «Crear clave de API» (o «Create API key») y cópiala.',
        'Vuelve a sôma y pégala',
        'Tu clave de Gemini',
        'Se guarda cifrada solo en este teléfono.',
        'Con la clave gratuita, Google puede leer y usar lo que envías para mejorar sus productos, así que evita las fotos con personas o documentos.',
        'Tengo clave de OpenAI o Anthropic',
        'Ahora no', 'Comprobar clave',
      ]) {
        if (!t3.text.includes(expected)) issues.push(`Tutorial 3 falta: ${expected}`);
      }
      if (t3.count !== 'Paso 3 de 4' || t3.steps !== 3 || t3.label !== 'Tu clave de Gemini' || t3.placeholder !== 'Pega aquí la clave' || t3.type !== 'password') {
        issues.push(`Tutorial 3 estructura: ${JSON.stringify(t3)}`);
      }

      await clickText('Abrir Google AI Studio');
      await waitFor(`(window.__tutorialCalls || []).filter((c) => c.cmd === 'open_ai_studio').length === 1`, 2000);

      // Empty key: no request, exact message.
      await clickText('Comprobar clave');
      await waitFor(`(document.querySelector('main [role="alert"]')?.textContent || '').includes('Pega tu clave para continuar.')`, 2000);
      const emptyErr = await evaluate(`({ alert: document.querySelector('main [role="alert"]')?.textContent || '', checks: (window.__tutorialCalls || []).filter((c) => c.cmd === 'tutorial_check_key').length })`);
      if (emptyErr.alert.trim() !== 'Pega tu clave para continuar.' || emptyErr.checks !== 0) {
        issues.push(`Tutorial 3 clave vacía: ${JSON.stringify(emptyErr)}`);
      }

      // Spaces and line breaks are removed; double tap sends one check; success advances to step 4.
      await fill('#tutorial-key', '  clave \n con espacios \t 123  ');
      await evaluate(`(() => {
        const b = Array.from(document.querySelectorAll('main button')).find((el) => el.textContent.includes('Comprobar clave'));
        if (!b) return false;
        b.click();
        b.click();
        return true;
      })()`);
      await waitH1('Tu meta del día', 5000);
      await check('S49 Tutorial 4');
      await assertHeadingFocus('Tutorial 4', 'Tu meta del día');
      await assertTargets('Tutorial 4');
      await waitFor(`(window.__tutorialCalls || []).some((c) => c.cmd === 'tutorial_set_state' && c.step === '4')`, 2000);
      const keyCalls = await tutorialCalls();
      const checks = keyCalls.filter((c) => c.cmd === 'tutorial_check_key');
      const saves = keyCalls.filter((c) => c.cmd === 'tutorial_save_key');
      if (checks.length !== 1) issues.push(`Tutorial doble toque envió ${checks.length} comprobaciones`);
      if (checks[0]?.key !== 'claveconespacios123') issues.push(`Tutorial clave sin espacios: ${JSON.stringify(checks[0])}`);
      if (saves.length !== 1 || saves[0]?.key !== 'claveconespacios123') issues.push(`Tutorial guardado: ${JSON.stringify(saves)}`);

      const t4 = await evaluate(`({
        count: document.querySelector('.tutorial-count')?.textContent.trim() || '',
        text: document.querySelector('main')?.textContent.replace(/\\s+/g, ' ').trim() || '',
        facts: document.querySelectorAll('.facts li').length,
      })`);
      for (const expected of [
        'Paso 4 de 4',
        'Tu meta del día',
        'Con tu peso, estatura y actividad, sôma calcula cuántas calorías te convienen. Sin plan, usa una meta provisional de 2.000 kcal.',
        'El número grande del inicio es lo que te queda por comer hoy.',
        'Las cantidades son estimaciones y no reemplazan a un profesional de la salud.',
        'Puedes volver a ver este tutorial en Ajustes.',
        'Más tarde', 'Crear mi plan',
      ]) {
        if (!t4.text.includes(expected)) issues.push(`Tutorial 4 falta: ${expected}`);
      }
      if (t4.count !== 'Paso 4 de 4' || t4.facts !== 3) issues.push(`Tutorial 4: ${JSON.stringify(t4)}`);

      await clickText('Más tarde');
      await waitH1('Hoy');
      await waitFor(`(window.__tutorialCalls || []).some((c) => c.cmd === 'tutorial_set_state' && c.step === 'done')`, 2000);

      // Skip works on every step without confirm and finishes the tutorial.
      await load('tutorial');
      await waitH1('Tómale foto a tu plato');
      await clickText('Saltar');
      await waitH1('Hoy');
      await waitFor(`(window.__tutorialCalls || []).some((c) => c.cmd === 'tutorial_set_state' && c.step === 'done')`, 2000);
      const skipState = await evaluate(`({ dialog: !!document.querySelector('[role="alertdialog"]'), done: (window.__tutorialCalls || []).some((c) => c.cmd === 'tutorial_set_state' && c.step === 'done') })`);
      if (!skipState.done || skipState.dialog) issues.push(`Tutorial saltar: ${JSON.stringify(skipState)}`);

      // Restart resumes the same step; back goes one step; back on step 1 behaves like Hoy.
      await load('tutorial-resume');
      await waitH1('Cuatro formas de anotar');
      await check('S49 Tutorial reanuda paso 2');
      await assertHeadingFocus('Tutorial reanuda', 'Cuatro formas de anotar');
      const resume = await evaluate(`document.querySelector('.tutorial-count')?.textContent.trim() || ''`);
      if (resume !== 'Paso 2 de 4') issues.push(`Tutorial reanudó: ${resume}`);
      await clickSelector('main button[aria-label="Paso anterior"]');
      await waitH1('Tómale foto a tu plato');
      await assertHeadingFocus('Tutorial atrás a paso 1', 'Tómale foto a tu plato');
      await evaluate(`window.history.back(); true`);
      await waitH1('Hoy');
      const afterBack = await tutorialCalls();
      if (!afterBack.some((c) => c.cmd === 'tutorial_set_state' && c.step === '1')) {
        issues.push('Tutorial al volver al paso 1 no guardó el paso');
      }
      if (afterBack.some((c) => c.cmd === 'tutorial_set_state' && c.step === 'done')) {
        issues.push('Tutorial atrás en paso 1 lo marcó terminado');
      }

      // Step 4 "Crear mi plan" finishes and opens Mi plan.
      await load('tutorial-step4');
      await waitH1('Tu meta del día');
      await clickText('Crear mi plan');
      await waitH1('Mi plan', 5000);
      await waitFor(`(window.__tutorialCalls || []).some((c) => c.cmd === 'tutorial_set_state' && c.step === 'done')`, 2000);
      await check('S49 Tutorial abre Mi plan');

      // "Tengo clave de OpenAI o Anthropic" finishes and opens Ajustes without touching data.
      await load('tutorial-other');
      await waitH1('Consigue tu clave gratis');
      await clickText('Tengo clave de OpenAI o Anthropic');
      await waitH1('Ajustes', 5000);
      await waitFor(`(window.__tutorialCalls || []).some((c) => c.cmd === 'tutorial_set_state' && c.step === 'done')`, 2000);
      await assertNoSettingsWrite('Tutorial otros proveedores');

      // Error copies keep the typed key and never save.
      for (const [scenario, expected] of [
        ['tutorial-key-rejected', 'Google no aceptó la clave. Si la acabas de crear, espera un minuto y vuelve a intentar.'],
        ['tutorial-key-network', 'No hay conexión. Revisa tu internet y vuelve a intentar.'],
        ['tutorial-key-other', 'No pude comprobar la clave. Vuelve a intentar.'],
      ]) {
        await load(scenario);
        await waitH1('Consigue tu clave gratis');
        await fill('#tutorial-key', 'clave-mala-visible');
        await clickText('Comprobar clave');
        await waitFor(`(document.querySelector('main [role="alert"]')?.textContent || '').length > 0`, 2500);
        const state = await evaluate(`({
          h1: document.querySelector('main h1')?.textContent || '',
          alert: (document.querySelector('main [role="alert"]')?.textContent || '').trim(),
          value: document.querySelector('#tutorial-key')?.value || '',
          calls: window.__tutorialCalls || [],
        })`);
        if (!state.h1.includes('Consigue tu clave gratis')) issues.push(`${scenario}: cambió de pantalla`);
        if (state.alert !== expected) issues.push(`${scenario}: mensaje ${JSON.stringify(state.alert)}`);
        if (state.alert.includes('clave-mala-visible')) issues.push(`${scenario}: la clave apareció en el error`);
        if (state.value !== 'clave-mala-visible') issues.push(`${scenario}: borró lo escrito`);
        if (state.calls.some((c) => c.cmd === 'tutorial_save_key')) issues.push(`${scenario}: guardó clave tras error`);
        await check(`S49 error ${scenario}`);
      }

      // Whitespace-only key: no request.
      await load('tutorial-key-empty');
      await waitH1('Consigue tu clave gratis');
      await fill('#tutorial-key', '  \n\t  ');
      await clickText('Comprobar clave');
      await waitFor(`(document.querySelector('main [role="alert"]')?.textContent || '').includes('Pega tu clave para continuar.')`, 2000);
      const whitespace = await evaluate(`({
        alert: (document.querySelector('main [role="alert"]')?.textContent || '').trim(),
        checks: (window.__tutorialCalls || []).filter((c) => c.cmd === 'tutorial_check_key').length,
      })`);
      if (whitespace.alert !== 'Pega tu clave para continuar.' || whitespace.checks !== 0) {
        issues.push(`Tutorial clave con espacios vacía: ${JSON.stringify(whitespace)}`);
      }

      // Leaving step 3 while a check is running never moves the user later.
      await load('tutorial-key-slow-leave');
      await waitH1('Consigue tu clave gratis');
      await fill('#tutorial-key', 'clave-lenta');
      await clickText('Comprobar clave');
      await waitFor(`(window.__tutorialCalls || []).some((c) => c.cmd === 'tutorial_check_key')`, 2000);
      await clickSelector('main button[aria-label="Paso anterior"]');
      await waitH1('Cuatro formas de anotar');
      await sleep(1000);
      const left = await evaluate(`({
        h1: document.querySelector('main h1')?.textContent || '',
        calls: window.__tutorialCalls || [],
      })`);
      if (!left.h1.includes('Cuatro formas de anotar')) issues.push(`Tutorial salió del paso 3 y luego cambió: ${left.h1}`);
      if (left.calls.some((c) => c.cmd === 'tutorial_save_key')) issues.push('Tutorial guardó clave al salir del paso 3');
      if (left.calls.filter((c) => c.cmd === 'tutorial_check_key').length !== 1) issues.push('Tutorial salida comprobaciones inesperadas');
      if (left.calls.some((c) => c.cmd === 'tutorial_set_state' && c.step === '4')) issues.push('Tutorial avanzó al paso 4 tras salir');

      // Opened from Ajustes with a key already stored: step 3 shows listo and never touches the key.
      await load('tutorial-from-settings');
      await waitH1('Hoy');
      await openSettings();
      await waitFor(`Array.from(document.querySelectorAll('main button.nav-row')).some((b) => b.textContent.includes('Ver el tutorial'))`, 3000);
      const clickedTutorial = await evaluate(`(() => {
        const b = Array.from(document.querySelectorAll('main button.nav-row')).find((el) => el.textContent.includes('Ver el tutorial'));
        if (!b) return false;
        b.click();
        return true;
      })()`);
      if (!clickedTutorial) issues.push('Ajustes: no encontré el botón Ver el tutorial');
      await waitH1('Tómale foto a tu plato', 4000);
      await waitFor(`(window.__tutorialCalls || []).some((c) => c.cmd === 'tutorial_begin')`, 2000);
      await clickText('Siguiente');
      await waitH1('Cuatro formas de anotar');
      await clickText('Siguiente');
      await waitH1('Consigue tu clave gratis');
      await waitFor(`(document.querySelector('main')?.textContent || '').includes('Ya tienes la IA lista.')`, 2500);
      await check('S49 Tutorial ya tiene IA lista');
      await assertHeadingFocus('Tutorial ya lista', 'Consigue tu clave gratis');
      const ready = await evaluate(`({
        text: document.querySelector('main')?.textContent.replace(/\\s+/g, ' ').trim() || '',
        input: !!document.querySelector('#tutorial-key'),
        check: Array.from(document.querySelectorAll('main button')).some((b) => b.textContent.includes('Comprobar clave')),
        next: Array.from(document.querySelectorAll('main button')).some((b) => b.textContent.trim() === 'Siguiente'),
        calls: window.__tutorialCalls || [],
        saves: (window.__settingsCalls || []).length,
        deleted: (window.__deletedAiKeys || []).length,
      })`);
      if (!ready.text.includes('Ya tienes la IA lista.') || !ready.next) issues.push(`Tutorial ya lista: ${JSON.stringify(ready)}`);
      if (ready.input || ready.check) issues.push(`Tutorial ya lista mostró campo o comprobar: ${JSON.stringify(ready)}`);
      if (ready.saves || ready.deleted) issues.push(`Tutorial ya lista tocó ajustes/clave: ${JSON.stringify(ready)}`);
      if (ready.calls.some((c) => c.cmd === 'tutorial_check_key' || c.cmd === 'tutorial_save_key')) {
        issues.push('Tutorial ya lista comprobó o guardó clave');
      }
      await clickText('Siguiente');
      await waitH1('Tu meta del día');
      await clickText('Más tarde');
      await waitH1('Hoy');
      await openSettings();
      await waitFor(`(document.querySelector('#key-saved')?.textContent || '').includes('Clave guardada')`, 3000);
      const keyKept = await evaluate(`({ saved: (document.querySelector('#key-saved')?.textContent || '').trim(), saves: (window.__settingsCalls || []).length, deleted: (window.__deletedAiKeys || []).length })`);
      if (!keyKept.saved.includes('Clave guardada') || keyKept.saves || keyKept.deleted) {
        issues.push(`Tutorial desde Ajustes tocó la clave existente: ${JSON.stringify(keyKept)}`);
      }

      // While the tutorial is open, an available update notice is not shown over it.
      await load('tutorial-update');
      await waitH1('Tómale foto a tu plato');
      await sleep(300);
      const updateWhileTutorial = await evaluate(`({
        card: !!document.querySelector('.update-card'),
        text: document.querySelector('main')?.textContent || '',
      })`);
      if (updateWhileTutorial.card || updateWhileTutorial.text.includes('Nueva versión')) {
        issues.push(`Tutorial mostró aviso de actualización encima: ${JSON.stringify(updateWhileTutorial)}`);
      }
      await check('S49 Tutorial sin aviso de actualización');

      // Existing users are never hijacked by the tutorial.
      await load('default');
      await waitH1('Hoy');
      const defaultView = await evaluate(`({
        h1: document.querySelector('main h1')?.textContent || '',
        tutorial: (document.querySelector('main')?.textContent || '').includes('Tómale foto a tu plato'),
      })`);
      if (!defaultView.h1.includes('Hoy') || defaultView.tutorial) {
        issues.push(`Tutorial secuestró escenario existente: ${JSON.stringify(defaultView)}`);
      }

      if (issues.length) {
        failures.push({ name: 'S49 Tutorial', issues });
        console.log(`FAIL S49 Tutorial\n     - ${issues.join('\n     - ')}`);
      } else {
        console.log('OK   S49 Tutorial  primera vez, pasos, clave, errores, reanudar, Ajustes y actualización');
      }
    }

    // ---------- Meta viewport ----------
    const viewport = await evaluate(
      `document.querySelector('meta[name="viewport"]')?.getAttribute('content') || ''`,
    );
    if (/user-scalable\s*=\s*no|maximum-scale\s*=\s*1(\.0+)?\b/i.test(viewport)) {
      failures.push({ name: 'Viewport', issues: [`zoom bloqueado: ${viewport}`] });
      console.log(`FAIL Viewport\n     - zoom bloqueado: ${viewport}`);
    } else {
      console.log(`OK   Viewport permite zoom  "${viewport}"`);
    }
  } catch (err) {
    failures.push({ name: 'Ejecución', issues: [String(err.stack || err)] });
    console.log(`FAIL ejecución\n     - ${err.stack || err}`);
  } finally {
    cdp.close();
    chrome.kill();
    server.close();
    try {
      rmSync(userDataDir, { recursive: true, force: true });
    } catch (_) {}
  }

  if (screenshots.length) {
    console.log('Capturas: ' + screenshots.join('\n'));
  }
  console.log(`\nPantallas comprobadas: ${visited.length}`);
  if (failures.length) {
    console.log(`RESULTADO: ${failures.reduce((n, f) => n + f.issues.length, 0)} problema(s) en ${failures.length} bloque(s)`);
    process.exit(1);
  }
  console.log('RESULTADO: accesibilidad OK');
}

main();
