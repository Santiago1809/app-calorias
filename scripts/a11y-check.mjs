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
    const delay = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
    const pad = (n) => String(n).padStart(2, '0');
    const d = new Date();
    const todayYmd = d.getFullYear() + '-' + pad(d.getMonth() + 1) + '-' + pad(d.getDate());
    const now = Math.floor(Date.now() / 1000);
    const smallPhoto =
      'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAusB9Wl2nWQAAAAASUVORK5CYII=';
    const nut = (kcal, protein_g, carbs_g, fat_g) => ({ kcal, protein_g, carbs_g, fat_g });
    let telemetryConfig = { enabled: false, url: '', level: 'basic', include_photos: false, has_token: false };
    if (scenario === 'diag-on') {
      telemetryConfig = {
        enabled: true,
        url: 'https://ejemplo-aleatorio.trycloudflare.com',
        level: 'basic',
        include_photos: false,
        has_token: true,
      };
    } else if (scenario === 'diag-token') {
      telemetryConfig = {
        enabled: true,
        url: 'https://ejemplo-aleatorio.trycloudflare.com',
        level: 'full',
        include_photos: true,
        has_token: true,
      };
    }
    let telemetryQueue = scenario === 'diag-token' ? 14 : 0;
    const telemetryStatusFor = () => {
      if (!telemetryConfig.enabled) {
        return {
          state: 'off',
          enabled: false,
          queue_len: telemetryQueue,
          dropped: 0,
          corrupt_lines: 0,
          last_ok_at: null,
          last_error: null,
          next_retry_in_s: null,
        };
      }
      if (scenario === 'diag-token') {
        return {
          state: 'token_invalid',
          enabled: true,
          queue_len: telemetryQueue,
          dropped: 0,
          corrupt_lines: 0,
          last_ok_at: now - 3600,
          last_error: 'HTTP 401',
          next_retry_in_s: null,
        };
      }
      if (!telemetryConfig.url || !telemetryConfig.has_token) {
        return {
          state: 'unconfigured',
          enabled: true,
          queue_len: telemetryQueue,
          dropped: 0,
          corrupt_lines: 0,
          last_ok_at: null,
          last_error: null,
          next_retry_in_s: null,
        };
      }
      return {
        state: 'active',
        enabled: true,
        queue_len: telemetryQueue,
        dropped: 0,
        corrupt_lines: 0,
        last_ok_at: now - 120,
        last_error: null,
        next_retry_in_s: null,
      };
    };
    const realMediaDevices = navigator.mediaDevices;
    const realGetUserMedia =
      realMediaDevices && realMediaDevices.getUserMedia
        ? realMediaDevices.getUserMedia.bind(realMediaDevices)
        : null;
    window.__dictationCalls = { transcribe: 0, cancel: 0, lastRate: null, lastPcmLen: 0 };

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
          { name: 'Arroz con pollo', grams: 300, nutrients: nut(455, 35, 45, 12) },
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
      if (scenario === 'excedido') {
        return {
          ...base,
          consumed: nut(2500, 130, 280, 90),
          remaining_kcal: -500,
        };
      }
      if (scenario === 'rutina-nokey') {
        return { ...base, has_api_key: false };
      }
      return base;
    }

    const measurements = [
      { date: '2026-12-01', weight_kg: 84, waist_cm: 94, neck_cm: 38, hip_cm: null },
      { date: '2026-12-10', weight_kg: 83.2, waist_cm: 93, neck_cm: 38, hip_cm: null },
      { date: '2026-12-17', weight_kg: 82.5, waist_cm: 92, neck_cm: 38, hip_cm: null },
    ];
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
    if (scenario === 'sin-plan') {
      overview.profile = null;
      overview.plan = null;
      overview.latest_measurement = null;
      overview.measurements = [];
      overview.progress = null;
    }

    const prefs = {
      days_per_week: 4,
      level: 'intermediate',
      session_minutes: 60,
      equipment: 'full_gym',
      limitations: null,
    };

    function routineFor(name) {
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
              exercises: [
                {
                  name: 'Press banca',
                  sets: 4,
                  reps: '10',
                  rest_seconds: 60,
                  notes: 'Sube 2,5 kg cuando completes todas las series.',
                },
                {
                  name: 'Press militar',
                  sets: 3,
                  reps: '8-10',
                  rest_seconds: 75,
                  notes: null,
                },
                {
                  name: 'Plancha',
                  sets: 1,
                  reps: '30 segundos',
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
                { name: 'Remo con barra', sets: 4, reps: '10', rest_seconds: 75, notes: null },
              ],
            },
            {
              label: 'Día 4 · Cuerpo completo',
              focus: 'Mixto',
              warmup: '5 minutos de salto de cuerda',
              exercises: [{ name: 'Peso muerto', sets: 3, reps: '8', rest_seconds: 120, notes: null }],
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
        image_data_url: smallPhoto,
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
      if (scenario === 'product-missing') {
        return {
          status: 'not_found',
          product: null,
          from_cache: false,
          stale: false,
          source: 'openfoodfacts',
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
          return todayFor();
        case 'load_settings':
          return { api_key: 'clave-de-ejemplo', model: 'gemini-3.5-flash-lite' };
        case 'save_settings':
          return null;
        case 'load_plan_overview':
        case 'save_plan':
        case 'save_measurement':
          return overview;
        case 'app_version':
          return '0.4.2';
        case 'check_update':
          if (scenario === 'update') {
            return {
              current_version: '0.4.2',
              latest_version: '0.4.3',
              available: true,
              notes: 'Mejoras de accesibilidad y del widget.',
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
          await delay(250);
          return routineFor('Rutina nueva de prueba');
        case 'save_routine':
          return p.record;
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
          if (scenario === 'analyze-api') {
            throw { kind: 'api', message: 'API key not valid. Please pass a valid API key.' };
          }
          if (scenario === 'analyze-bad') {
            throw { kind: 'badResponse', message: 'Respuesta sin alimentos' };
          }
          await delay(700);
          return [
            { name: 'Arroz con pollo', grams: 300, nutrients: nut(455, 35, 45, 12) },
            { name: 'Ensalada', grams: 120, nutrients: nut(80, 2, 8, 5) },
          ];
        case 'lookup_barcode':
          await delay(350);
          if (scenario === 'lookup-error') throw 'No hay conexión con Open Food Facts.';
          return productFor();
        case 'decode_barcode_image':
          throw { kind: 'noBarcode', message: 'No se detectó un código' };
        case 'read_nutrition_label':
          await delay(600);
          if (scenario === 'label-error') {
            throw { kind: 'network', message: 'Sin conexión' };
          }
          return {
            name: 'Producto de etiqueta',
            per_100g: nut(250, 10, 30, 8),
            serving_g: 30,
          };
        case 'save_meal':
          return 99;
        case 'delete_meal':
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
              image_data_url: null,
            },
            from_cache: false,
            stale: false,
            source: 'custom',
          };
        }
        case 'delete_custom_product':
          return null;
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
          return '/tmp/soma.apk';
        case 'install_update':
          return { needs_permission: false };
        case 'open_update_url':
          return null;
        case 'telemetry_get_config':
          return { ...telemetryConfig };
        case 'telemetry_set_config':
          telemetryConfig = {
            enabled: !!p.enabled,
            url: p.url || '',
            level: p.level || 'basic',
            include_photos: !!p.enabled && p.level === 'full' && !!p.include_photos,
            has_token: p.token !== undefined && p.token !== null ? true : telemetryConfig.has_token,
          };
          return { ...telemetryConfig };
        case 'telemetry_status':
          return telemetryStatusFor();
        case 'telemetry_send_test':
          await delay(80);
          return 'OK · 1 evento aceptado';
        case 'telemetry_clear_queue':
          telemetryQueue = 0;
          return null;
        case 'telemetry_event':
          window.__telemetryEvents = window.__telemetryEvents || [];
          window.__telemetryEvents.push(p);
          return null;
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
              scenario.startsWith('dictation-') &&
              scenario !== 'dictation-denied' &&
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

    window.__TAURI__ = { core: { invoke } };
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
    if (dialogButtons.length < 2) {
      issues.push('el diálogo necesita dos botones');
    } else {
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

  const load = async (scenario) => {
    const url = `http://127.0.0.1:${port}/index.html?scenario=${encodeURIComponent(scenario)}`;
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
    await clickText('Editar mi plan');
    await waitH1('Mi plan');
    await check('Mi plan');
    await clickText('Volver a Ajustes');
    await waitH1('Ajustes');
    await clickText('Ver progreso');
    await waitH1('Progreso');
    await check('Progreso');
    await clickText('Volver a Ajustes');
    await waitH1('Ajustes');
    await clickText('Volver');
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

    // ---------- Dictado de voz (solo si el build incluye la feature) ----------
    await load('dictation-denied');
    await waitH1('Hoy');
    await clickSelector('button[aria-label="Escribir comida"]');
    await waitH1('Nueva comida');
    const dictationEnabled = await evaluate(
      `!!document.querySelector('button[aria-label="Dictar con la voz"]')`,
    );
    if (!dictationEnabled) {
      console.log('dictado desactivado en este build: escenarios omitidos');
      const dockInfo = await evaluate(
        `(() => {
          const dock = document.querySelector('main .dock');
          if (!dock) return { missing: true };
          const buttons = Array.from(dock.querySelectorAll('button, a[href]')).map((b) => {
            const r = b.getBoundingClientRect();
            const norm = (t) => (t || '').replace(/\\s+/g, ' ').trim();
            return { text: norm(b.textContent), width: Math.round(r.width), height: Math.round(r.height) };
          });
          return { missing: false, buttons };
        })()`,
      );
      const dockIssues = [];
      if (dockInfo.missing) dockIssues.push('no hay dock en la pantalla de texto');
      else {
        if (dockInfo.buttons.length !== 1) {
          dockIssues.push(`el dock debe tener solo un botón: ${JSON.stringify(dockInfo.buttons)}`);
        }
        const only = dockInfo.buttons[0];
        if (!only || only.text !== 'Estimar comida') {
          dockIssues.push(`el único botón del dock no es Estimar comida: ${JSON.stringify(only)}`);
        } else {
          if (only.width < Math.round(360 * 0.8)) dockIssues.push(`Estimar comida es muy angosto: ${only.width}px`);
          if (only.height < 44) dockIssues.push(`Estimar comida es muy bajo: ${only.height}px`);
        }
      }
      const hasDictar = await evaluate(
        `!!Array.from(document.querySelectorAll('button')).find((b) => (b.getAttribute('aria-label') || '').includes('Dictar') || (b.textContent || '').includes('Dictar'))`,
      );
      if (hasDictar) dockIssues.push('aparece un botón de dictado en el build sin feature');
      if (dockIssues.length) {
        failures.push({ name: 'Dock sin dictado', issues: dockIssues });
        console.log(`FAIL Dock sin dictado\n     - ${dockIssues.join('\n     - ')}`);
      } else {
        console.log(`OK   Dock sin dictado  único botón "Estimar comida" ${dockInfo.buttons[0].width}x${dockInfo.buttons[0].height}`);
      }
      // El bundle sin feature no debe incluir la lógica de dictado (AudioContext,
      // worklet, comandos del puente ni el nombre accesible del botón).
      const { spawnSync } = await import('node:child_process');
      const grepCount = (pattern) => {
        const res = spawnSync('grep', ['-racE', pattern, DIST], { encoding: 'utf8' });
        const out = (res.stdout || '').trim();
        if (!out) return 0;
        return out.split('\n').reduce((n, line) => n + Number(line.split(':').pop() || 0), 0);
      };
      const bundleChecks = [
        ['AudioContext', 'AudioContext'],
        ['dictado (Dictar con la voz)', 'Dictar con la voz'],
        ['transcribe_audio', 'transcribe_audio'],
        ['cancel_transcription', 'cancel_transcription'],
        ['SomaRecProcessor', 'SomaRecProcessor'],
      ];
      const bundleIssues = [];
      for (const [label, pattern] of bundleChecks) {
        const count = grepCount(pattern);
        if (count !== 0) bundleIssues.push(`${label} aparece ${count} vez/veces en ui/dist`);
      }
      if (bundleIssues.length) {
        failures.push({ name: 'Bundle sin dictado', issues: bundleIssues });
        console.log(`FAIL Bundle sin dictado\n     - ${bundleIssues.join('\n     - ')}`);
      } else {
        console.log('OK   Bundle sin dictado  sin AudioContext, Dictar con la voz, transcribe_audio, cancel_transcription ni SomaRecProcessor');
      }
      await check('Texto sin dictado');
    } else {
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

    // ---------- Diagnóstico (S20/T45) ----------
    await load('default');
    await waitH1('Hoy');
    await openSettings();
    await clickSelector('button.nav-row');
    await waitDocTitle('Diagnóstico');
    await check('Diagnóstico apagado');
    // Encender sin URL ni token: marcar campos y no guardar.
    await clickSelector('.diag-switch button[role="switch"]');
    await sleep(80);
    await clickText('Guardar');
    const sawInvalid = await waitFor(
      `document.querySelector('#dg-url')?.getAttribute('aria-invalid') === 'true' && document.querySelector('#dg-token')?.getAttribute('aria-invalid') === 'true'`,
      2000,
    );
    if (!sawInvalid) throw new Error('Diagnóstico no marcó URL y token inválidos');
    const saveDisabled = await evaluate(
      `(() => { const b = Array.from(document.querySelectorAll('main .dock button')).find((x) => x.textContent.includes('Guardar')); return b ? b.disabled : null; })()`,
    );
    if (saveDisabled !== false) {
      failures.push({ name: 'Diagnóstico sin configurar', issues: [`dock Guardar disabled=${saveDisabled}`] });
      console.log(`FAIL Diagnóstico sin configurar\n     - dock Guardar disabled=${saveDisabled}`);
    }
    await evaluate(`document.querySelector('main h1').focus(); true`);
    await check('Diagnóstico sin configurar');
    await clickText('Volver');
    await waitFor(`!!document.querySelector('[role="alertdialog"]')`, 2000);
    await waitFor(`document.activeElement && document.activeElement.closest('[role="alertdialog"]') !== null`, 2000);
    await sleep(80);
    await check('Diagnóstico salir sin guardar');
    const leaveCopy = await evaluate(
      `(() => { const d = document.querySelector('[role="alertdialog"]'); return d ? d.textContent.replace(/\\s+/g, ' ').trim() : ''; })()`,
    );
    if (!leaveCopy.includes('Seguir editando') || !leaveCopy.includes('Salir sin guardar')) {
      failures.push({ name: 'Diagnóstico diálogo salir', issues: [`copy inesperado: ${leaveCopy}`] });
    }
    await clickText('Seguir editando');
    await waitFor(`!document.querySelector('[role="alertdialog"]')`, 2000);
    await sleep(60);
    await clickSelector('.diag-switch button[role="switch"]');
    await sleep(60);
    await clickText('Volver');
    await waitH1('Ajustes');

    // Activo: banner, prueba, cola deshabilitada en 0, salir descartando.
    await load('diag-on');
    await waitH1('Hoy');
    await openSettings();
    await clickSelector('button.nav-row');
    await waitDocTitle('Diagnóstico');
    await check('Diagnóstico activo');
    const activeBanner = await evaluate(
      `(() => { const b = document.querySelector('.diag-status'); return b ? { role: b.getAttribute('role'), text: b.textContent.replace(/\\s+/g, ' ').trim() } : null; })()`,
    );
    if (!activeBanner || activeBanner.role !== 'status' || !activeBanner.text.includes('Conectado') || !activeBanner.text.includes('Último envío hace 2 min') || !activeBanner.text.includes('0 eventos en cola')) {
      failures.push({ name: 'Diagnóstico banner activo', issues: [JSON.stringify(activeBanner)] });
      console.log(`FAIL Diagnóstico banner activo\n     - ${JSON.stringify(activeBanner)}`);
    } else {
      console.log(`OK   Diagnóstico banner activo  "${activeBanner.text}"`);
    }
    const clearAtZero = await evaluate(
      `(() => { const b = Array.from(document.querySelectorAll('button')).find((x) => x.textContent.trim() === 'Borrar la cola'); return b ? b.disabled : null; })()`,
    );
    if (clearAtZero !== true) {
      failures.push({ name: 'Diagnóstico cola 0', issues: [`Borrar la cola disabled=${clearAtZero}`] });
      console.log(`FAIL Diagnóstico cola 0\n     - Borrar la cola disabled=${clearAtZero}`);
    } else {
      console.log('OK   Diagnóstico cola 0  Borrar la cola deshabilitado');
    }
    const savedToken = await evaluate(
      `(() => { const i = document.querySelector('#dg-token'); return i ? { value: i.value, placeholder: i.placeholder, type: i.type } : null; })()`,
    );
    if (!savedToken || savedToken.value !== '' || !savedToken.placeholder.startsWith('••') || savedToken.type !== 'password') {
      failures.push({ name: 'Diagnóstico token', issues: [`token inesperado: ${JSON.stringify(savedToken)}`] });
      console.log(`FAIL Diagnóstico token\n     - token inesperado: ${JSON.stringify(savedToken)}`);
    } else {
      console.log('OK   Diagnóstico token  vacío, enmascarado y placeholder oculto');
    }
    await clickText('Enviar evento de prueba');
    const sawTest = await waitFor(
      `Array.from(document.querySelectorAll('main p')).some((p) => p.textContent.includes('OK · 1 evento aceptado'))`,
      2500,
    );
    if (!sawTest) throw new Error('No se mostró el resultado de la prueba');
    const testStatus = await evaluate(
      `(() => { const p = Array.from(document.querySelectorAll('main p')).find((x) => x.textContent.includes('OK · 1 evento aceptado')); return p ? p.getAttribute('role') : null; })()`,
    );
    if (testStatus !== 'status') {
      failures.push({ name: 'Diagnóstico prueba', issues: [`role=${testStatus}`] });
      console.log(`FAIL Diagnóstico prueba\n     - role=${testStatus}`);
    } else {
      console.log('OK   Diagnóstico prueba  "OK · 1 evento aceptado" role=status');
    }
    await clickSelector('.diag-switch button[role="switch"]');
    await sleep(60);
    await clickText('Volver');
    await waitFor(`!!document.querySelector('[role="alertdialog"]')`, 2000);
    await waitFor(`document.activeElement && document.activeElement.closest('[role="alertdialog"]') !== null`, 2000);
    await clickText('Salir sin guardar');
    await waitH1('Ajustes');

    // Token rechazado: alerta, cola 14, dock Guardar y reanudar, diálogo destructivo.
    await load('diag-token');
    await waitH1('Hoy');
    await openSettings();
    await clickSelector('button.nav-row');
    await waitDocTitle('Diagnóstico');
    await check('Diagnóstico token rechazado');
    const invalidBanner = await evaluate(
      `(() => { const b = document.querySelector('.diag-status'); const dock = document.querySelector('main .dock button'); return { role: b?.getAttribute('role'), text: b?.textContent.replace(/\\s+/g, ' ').trim(), dock: dock?.textContent.trim(), tokenInvalid: document.querySelector('#dg-token')?.getAttribute('aria-invalid') }; })()`,
    );
    if (!invalidBanner || invalidBanner.role !== 'alert' || !invalidBanner.text.includes('El recolector rechazó el token') || !invalidBanner.text.includes('(14)') || invalidBanner.dock !== 'Guardar y reanudar' || invalidBanner.tokenInvalid !== 'true') {
      failures.push({ name: 'Diagnóstico token rechazado', issues: [JSON.stringify(invalidBanner)] });
      console.log(`FAIL Diagnóstico token rechazado\n     - ${JSON.stringify(invalidBanner)}`);
    } else {
      console.log(`OK   Diagnóstico token rechazado  "${invalidBanner.text}" dock="${invalidBanner.dock}"`);
    }
    await clickText('Borrar la cola');
    await waitFor(`!!document.querySelector('[role="alertdialog"]')`, 2000);
    await waitFor(`document.activeElement && document.activeElement.closest('[role="alertdialog"]') !== null`, 2000);
    await sleep(80);
    await check('Diagnóstico borrar cola');
    const clearCopy = await evaluate(
      `(() => { const d = document.querySelector('[role="alertdialog"]'); return d ? d.textContent.replace(/\\s+/g, ' ').trim() : ''; })()`,
    );
    if (!clearCopy.includes('¿Borrar la cola?') || !clearCopy.includes('Se pierden 14 eventos que aún no se enviaron. Tus comidas no se tocan.') || !clearCopy.includes('Conservar la cola') || !clearCopy.includes('Sí, borrar')) {
      failures.push({ name: 'Diagnóstico diálogo cola', issues: [`copy inesperado: ${clearCopy}`] });
      console.log(`FAIL Diagnóstico diálogo cola\n     - copy inesperado: ${clearCopy}`);
    }
    await clickText('Conservar la cola');
    await waitFor(`!document.querySelector('[role="alertdialog"]')`, 2000);
    await sleep(80);
    // Confirmar borrado de verdad limpia la cola.
    await clickText('Borrar la cola');
    await waitFor(`document.activeElement && document.activeElement.closest('[role="alertdialog"]') !== null`, 2000);
    await sleep(80);
    await clickText('Sí, borrar');
    const sawEmptyQueue = await waitFor(
      `Array.from(document.querySelectorAll('main h2')).some((h) => h.textContent.includes('0 eventos pendientes'))`,
      2500,
    );
    if (!sawEmptyQueue) throw new Error('La cola no quedó en 0 tras borrar');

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
