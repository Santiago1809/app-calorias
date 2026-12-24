// Pure request validation, upstream rebuild and response reduction for the
// free AI Edge Function. No Deno APIs here so node --test can run it directly.

export type Env = Record<string, string | undefined>;

export type Deps = {
  env: Env;
  fetch: typeof fetch;
  timeoutMs?: number;
  totalTimeoutMs?: number;
  attemptTimeoutMs?: number;
};

type ErrorCode =
  | "bad_request"
  | "unauthorized"
  | "consent_required"
  | "method_not_allowed"
  | "too_large"
  | "daily_limit"
  | "upstream"
  | "paused"
  | "region"
  | "not_found";

const MESSAGES: Record<ErrorCode, string> = {
  bad_request: "Petición inválida.",
  unauthorized: "No autorizado.",
  consent_required: "Activa la IA gratis primero.",
  method_not_allowed: "Método no permitido.",
  too_large: "La petición es demasiado grande.",
  daily_limit: "Ya usaste tus análisis gratis de hoy. Mañana tienes más.",
  upstream: "La IA no respondió. Intenta de nuevo.",
  paused:
    "La IA gratis está en pausa por ahora. Intenta más tarde o usa tu propia clave en Ajustes.",
  region: "sôma solo está disponible en Colombia por ahora.",
  not_found: "Ruta no encontrada.",
};

const MAX_BODY_BYTES = 12 * 1024 * 1024;
const MAX_TEXT_CHARS = 60000;
const MAX_IMAGES = 6;
const MAX_SCHEMA_CHARS = 20000;
const IMAGE_URL_RE = /^data:image\/(jpeg|png|webp);base64,[A-Za-z0-9+/]+={0,2}$/;
const SCHEMA_NAME_RE = /^[A-Za-z0-9_-]{1,64}$/;
const VALID_PATHS = new Set([
  "/free-ai/chat/completions",
  "/functions/v1/free-ai/chat/completions",
]);
const GEMINI_URL =
  "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions";
const DEFAULT_MODELS = [
  "gemini-3.5-flash-lite",
  "gemini-3.1-flash-lite",
  "gemini-3.5-flash",
  "gemini-3.6-flash",
];
const MAX_MODELS = 6;
const MODEL_NAME_RE = /^[a-z0-9.-]{1,64}$/;
const DEFAULT_USER_DAILY_LIMIT = 40;
const DEFAULT_GLOBAL_DAILY_LIMIT = 1500;
const DEFAULT_MAX_TOKENS = 6000;
const DEFAULT_TOTAL_TIMEOUT_MS = 40000;
const DEFAULT_ATTEMPT_TIMEOUT_MS = 20000;
const MIN_ATTEMPT_BUDGET_MS = 1000;

function jsonResponse(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: {
      "Content-Type": "application/json; charset=utf-8",
      "Cache-Control": "no-store",
    },
  });
}

function errorResponse(status: number, code: ErrorCode): Response {
  return jsonResponse(status, {
    error: { code, message: MESSAGES[code] },
  });
}

function isPlainObject(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function parseKeyDict(raw: string | undefined): Record<string, unknown> | null {
  if (!raw) return null;
  try {
    const value = JSON.parse(raw);
    return isPlainObject(value) ? value : null;
  } catch {
    return null;
  }
}

function resolveNamedKey(
  dictEnv: string | undefined,
  fallback: string | undefined,
): string {
  const dict = parseKeyDict(dictEnv);
  const fromDict =
    dict && typeof dict["default"] === "string"
      ? (dict["default"] as string).trim()
      : "";
  if (fromDict) return fromDict;
  return (fallback ?? "").trim();
}

function resolveServiceKey(env: Env): string {
  return resolveNamedKey(env["SUPABASE_SECRET_KEYS"], env["SUPABASE_SERVICE_ROLE_KEY"]);
}

function resolvePublishableKey(env: Env): string {
  return resolveNamedKey(
    env["SUPABASE_PUBLISHABLE_KEYS"],
    env["SUPABASE_ANON_KEY"],
  );
}

function serviceHeaders(serviceKey: string, withJson: boolean): Record<string, string> {
  const headers: Record<string, string> = { apikey: serviceKey };
  // New sb_secret_ keys are rejected when also sent as a bearer token.
  if (!serviceKey.startsWith("sb_secret_")) {
    headers["Authorization"] = `Bearer ${serviceKey}`;
  }
  if (withJson) headers["Content-Type"] = "application/json";
  return headers;
}

function parsePositiveInt(raw: string | undefined, fallback: number): number {
  if (raw === undefined || raw.trim() === "") return fallback;
  const n = Number(raw);
  if (!Number.isFinite(n) || !Number.isInteger(n) || n < 0) return fallback;
  return n;
}

function parseMaxTokens(raw: string | undefined): number {
  const n = parsePositiveInt(raw, DEFAULT_MAX_TOKENS);
  return n > 0 ? n : DEFAULT_MAX_TOKENS;
}

async function readBodyBounded(req: Request): Promise<Uint8Array | null> {
  const contentLength = req.headers.get("content-length");
  if (contentLength !== null) {
    const declared = Number(contentLength);
    if (Number.isFinite(declared) && declared > MAX_BODY_BYTES) {
      try {
        await req.body?.cancel();
      } catch {
        // ignore cancellation errors
      }
      return null;
    }
  }
  if (!req.body) return new Uint8Array(0);
  const reader = req.body.getReader();
  const chunks: Uint8Array[] = [];
  let total = 0;
  try {
    while (true) {
      const { done, value } = await reader.read();
      if (done) break;
      if (!value) continue;
      total += value.byteLength;
      if (total > MAX_BODY_BYTES) {
        try {
          await reader.cancel();
        } catch {
          // ignore cancellation errors
        }
        return null;
      }
      chunks.push(value);
    }
  } finally {
    try {
      reader.releaseLock();
    } catch {
      // lock already released
    }
  }
  const out = new Uint8Array(total);
  let offset = 0;
  for (const chunk of chunks) {
    out.set(chunk, offset);
    offset += chunk.byteLength;
  }
  return out;
}

type RebuiltRequest = {
  messages: Array<{ role: "user"; content: string | Array<Record<string, unknown>> }>;
  max_tokens: number;
  response_format: {
    type: "json_schema";
    json_schema: { name: string; strict: boolean; schema: Record<string, unknown> };
  };
};

type BuildResult =
  | { ok: true; request: RebuiltRequest }
  | { ok: false; reason: "bad_request" };

export function rebuildRequest(payload: unknown, env: Env): BuildResult {
  const bad: BuildResult = { ok: false, reason: "bad_request" };
  if (!isPlainObject(payload)) return bad;

  const messages = payload["messages"];
  if (!Array.isArray(messages) || messages.length !== 1) return bad;
  const message = messages[0];
  if (!isPlainObject(message) || message["role"] !== "user") return bad;

  const content = message["content"];
  let text = "";
  const imageUrls: string[] = [];
  if (typeof content === "string") {
    text = content;
  } else if (Array.isArray(content)) {
    let textParts = 0;
    for (const part of content) {
      if (!isPlainObject(part)) return bad;
      if (part["type"] === "text") {
        textParts += 1;
        if (textParts > 1 || typeof part["text"] !== "string") return bad;
        text = part["text"] as string;
      } else if (part["type"] === "image_url") {
        const imageUrl = part["image_url"];
        if (!isPlainObject(imageUrl) || typeof imageUrl["url"] !== "string") {
          return bad;
        }
        const url = imageUrl["url"] as string;
        if (!IMAGE_URL_RE.test(url)) return bad;
        imageUrls.push(url);
      } else {
        return bad;
      }
    }
    if (textParts !== 1) return bad;
  } else {
    return bad;
  }
  if (text.length < 1 || text.length > MAX_TEXT_CHARS) return bad;
  if (imageUrls.length > MAX_IMAGES) return bad;

  const responseFormat = payload["response_format"];
  if (
    !isPlainObject(responseFormat) ||
    responseFormat["type"] !== "json_schema" ||
    !isPlainObject(responseFormat["json_schema"])
  ) {
    return bad;
  }
  const jsonSchema = responseFormat["json_schema"];
  const schema = jsonSchema["schema"];
  if (!isPlainObject(schema)) return bad;
  const serializedSchema = JSON.stringify(schema);
  if (serializedSchema === undefined || serializedSchema.length > MAX_SCHEMA_CHARS) {
    return bad;
  }
  let schemaName = "soma_response";
  if (jsonSchema["name"] !== undefined) {
    if (
      typeof jsonSchema["name"] !== "string" ||
      !SCHEMA_NAME_RE.test(jsonSchema["name"] as string)
    ) {
      return bad;
    }
    schemaName = jsonSchema["name"] as string;
  }
  let strict = false;
  if (jsonSchema["strict"] !== undefined) {
    if (typeof jsonSchema["strict"] !== "boolean") return bad;
    strict = jsonSchema["strict"] as boolean;
  }

  const rebuiltContent: string | Array<Record<string, unknown>> =
    imageUrls.length === 0
      ? text
      : [
          { type: "text", text },
          ...imageUrls.map((url) => ({
            type: "image_url",
            image_url: { url },
          })),
        ];

  return {
    ok: true,
    request: {
      messages: [{ role: "user", content: rebuiltContent }],
      max_tokens: parseMaxTokens(env["FREE_AI_MAX_TOKENS"]),
      response_format: {
        type: "json_schema",
        json_schema: {
          name: schemaName,
          strict,
          schema,
        },
      },
    },
  };
}

type ReducedChoice = {
  finish_reason: string | null;
  message: {
    role: string;
    content: string | null;
    refusal: string | null;
  };
};

export type ReducedResponse = { choices: ReducedChoice[] };

export function reduceResponse(raw: unknown): ReducedResponse | null {
  if (!isPlainObject(raw)) return null;
  const choices = raw["choices"];
  if (!Array.isArray(choices) || choices.length === 0) return null;
  const reduced: ReducedChoice[] = [];
  for (const choice of choices) {
    if (!isPlainObject(choice)) return null;
    const message = choice["message"];
    if (!isPlainObject(message)) return null;
    const finishReason = choice["finish_reason"];
    const role = message["role"];
    const content = message["content"];
    const refusal = message["refusal"];
    if (finishReason !== null && finishReason !== undefined && typeof finishReason !== "string") {
      return null;
    }
    if (typeof role !== "string") return null;
    if (content !== null && content !== undefined && typeof content !== "string") {
      return null;
    }
    if (refusal !== null && refusal !== undefined && typeof refusal !== "string") {
      return null;
    }
    reduced.push({
      finish_reason: (finishReason as string | null | undefined) ?? null,
      message: {
        role,
        content: (content as string | null | undefined) ?? null,
        refusal: (refusal as string | null | undefined) ?? null,
      },
    });
  }
  return { choices: reduced };
}

export function resolveModels(raw: string | undefined): string[] {
  if (raw === undefined || raw.trim() === "") return [...DEFAULT_MODELS];
  const parts = raw.split(",").map((part) => part.trim());
  if (parts.length === 0 || parts.some((part) => !MODEL_NAME_RE.test(part))) {
    return [...DEFAULT_MODELS];
  }
  const unique: string[] = [];
  for (const part of parts) {
    if (!unique.includes(part)) unique.push(part);
  }
  if (unique.length === 0 || unique.length > MAX_MODELS) return [...DEFAULT_MODELS];
  return unique;
}

function isUsableChoice(choice: ReducedChoice): boolean {
  if (choice.finish_reason === "content_filter") return true;
  if (typeof choice.message.refusal === "string" && choice.message.refusal.trim() !== "") {
    return true;
  }
  return typeof choice.message.content === "string" && choice.message.content.trim() !== "";
}

function hasUsableChoice(reduced: ReducedResponse): boolean {
  return reduced.choices.some(isUsableChoice);
}

async function readJsonSafe(response: Response): Promise<unknown> {
  try {
    return await response.json();
  } catch {
    return undefined;
  }
}

type AttemptResult =
  | { kind: "response"; response: Response; text: string }
  | { kind: "timeout" }
  | { kind: "network" };

class AttemptTimeout extends Error {}

async function runAttempt(
  fetchImpl: typeof fetch,
  body: string,
  apiKey: string,
  timeoutMs: number,
): Promise<AttemptResult> {
  const controller = new AbortController();
  let timedOut = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const timeoutPromise = new Promise<never>((_resolve, reject) => {
    timer = setTimeout(() => {
      timedOut = true;
      controller.abort();
      reject(new AttemptTimeout("attempt timeout"));
    }, timeoutMs);
  });
  const work = (async () => {
    const response = await fetchImpl(GEMINI_URL, {
      method: "POST",
      headers: {
        Authorization: `Bearer ${apiKey}`,
        "Content-Type": "application/json",
      },
      body,
      signal: controller.signal,
    });
    const text = await response.text();
    return { response, text };
  })();
  try {
    const result = await Promise.race([work, timeoutPromise]);
    return { kind: "response", response: result.response, text: result.text };
  } catch (error) {
    if (timedOut || error instanceof AttemptTimeout) return { kind: "timeout" };
    return { kind: "network" };
  } finally {
    if (timer !== undefined) clearTimeout(timer);
  }
}

export async function handleRequest(req: Request, deps: Deps): Promise<Response> {
  const url = new URL(req.url);
  if (!VALID_PATHS.has(url.pathname)) {
    return errorResponse(404, "not_found");
  }
  if (req.method !== "POST") {
    const response = errorResponse(405, "method_not_allowed");
    response.headers.set("Allow", "POST");
    return response;
  }

  // S47: reject by Cloudflare country before touching the body, session or quota.
  const country = req.headers.get("cf-ipcountry");
  if (country !== null && country !== "CO") {
    return errorResponse(403, "region");
  }

  const rawBody = await readBodyBounded(req);
  if (rawBody === null) return errorResponse(413, "too_large");

  let payload: unknown;
  try {
    payload = JSON.parse(new TextDecoder().decode(rawBody));
  } catch {
    return errorResponse(400, "bad_request");
  }

  const env = deps.env;
  const rebuilt = rebuildRequest(payload, env);
  if (!rebuilt.ok) return errorResponse(400, "bad_request");

  const supabaseUrl = (env["SUPABASE_URL"] ?? "").trim().replace(/\/+$/, "");
  const publishableKey = resolvePublishableKey(env);
  const serviceKey = resolveServiceKey(env);

  const authHeader = (req.headers.get("authorization") ?? "").trim();
  const tokenMatch = /^Bearer\s+(\S+)$/i.exec(authHeader);
  if (!tokenMatch) return errorResponse(401, "unauthorized");
  const userToken = tokenMatch[1];

  let userId = "";
  try {
    const userResponse = await deps.fetch(`${supabaseUrl}/auth/v1/user`, {
      method: "GET",
      headers: {
        apikey: publishableKey,
        Authorization: `Bearer ${userToken}`,
      },
    });
    if (userResponse.status === 401 || userResponse.status === 403) {
      return errorResponse(401, "unauthorized");
    }
    if (!userResponse.ok) return errorResponse(502, "upstream");
    const user = await readJsonSafe(userResponse);
    if (
      !isPlainObject(user) ||
      typeof user["id"] !== "string" ||
      user["id"].length === 0 ||
      user["is_anonymous"] === true
    ) {
      return errorResponse(401, "unauthorized");
    }
    userId = user["id"];
  } catch {
    return errorResponse(502, "upstream");
  }

  const geminiKey = (env["GEMINI_API_KEY"] ?? "").trim();
  if (!geminiKey || !serviceKey) {
    return errorResponse(503, "paused");
  }

  const userLimit = parsePositiveInt(
    env["FREE_AI_USER_DAILY_LIMIT"],
    DEFAULT_USER_DAILY_LIMIT,
  );
  const globalLimit = parsePositiveInt(
    env["FREE_AI_GLOBAL_DAILY_LIMIT"],
    DEFAULT_GLOBAL_DAILY_LIMIT,
  );

  let day = "";
  let consumed = false;
  try {
    const consumeResponse = await deps.fetch(
      `${supabaseUrl}/rest/v1/rpc/free_ai_consume`,
      {
        method: "POST",
        headers: serviceHeaders(serviceKey, true),
        body: JSON.stringify({
          p_user: userId,
          p_user_limit: userLimit,
          p_global_limit: globalLimit,
        }),
      },
    );
    if (!consumeResponse.ok) return errorResponse(502, "upstream");
    const consumedBody = await readJsonSafe(consumeResponse);
    if (!isPlainObject(consumedBody) || typeof consumedBody["result"] !== "string") {
      return errorResponse(502, "upstream");
    }
    const result = consumedBody["result"];
    if (result === "consent_required") {
      return errorResponse(403, "consent_required");
    }
    if (result === "daily_limit") {
      return errorResponse(429, "daily_limit");
    }
    if (result === "paused") {
      return errorResponse(503, "paused");
    }
    if (result !== "ok") {
      return errorResponse(502, "upstream");
    }
    if (typeof consumedBody["day"] !== "string" || consumedBody["day"].length === 0) {
      return errorResponse(502, "upstream");
    }
    day = consumedBody["day"];
    consumed = true;
  } catch {
    return errorResponse(502, "upstream");
  }

  let refunded = false;
  const refundOnce = async (): Promise<void> => {
    if (!consumed || refunded) return;
    refunded = true;
    try {
      const response = await deps.fetch(
        `${supabaseUrl}/rest/v1/rpc/free_ai_refund`,
        {
          method: "POST",
          headers: serviceHeaders(serviceKey, true),
          body: JSON.stringify({ p_user: userId, p_day: day }),
        },
      );
      try {
        await response.text();
      } catch {
        // ignore body read errors on refund
      }
    } catch {
      // refund failures must not change the answer
    }
  };

  const totalTimeoutMs =
    typeof deps.totalTimeoutMs === "number" && deps.totalTimeoutMs > 0
      ? deps.totalTimeoutMs
      : typeof deps.timeoutMs === "number" && deps.timeoutMs > 0
        ? deps.timeoutMs
        : DEFAULT_TOTAL_TIMEOUT_MS;
  const attemptTimeoutMs =
    typeof deps.attemptTimeoutMs === "number" && deps.attemptTimeoutMs > 0
      ? deps.attemptTimeoutMs
      : DEFAULT_ATTEMPT_TIMEOUT_MS;

  const models = resolveModels(env["FREE_AI_MODELS"]);
  const deadline = Date.now() + totalTimeoutMs;
  let attempts = 0;
  let all429 = true;

  for (const model of models) {
    const remaining = deadline - Date.now();
    if (remaining < MIN_ATTEMPT_BUDGET_MS) break;
    const attemptBudget = Math.min(attemptTimeoutMs, remaining);
    attempts += 1;
    const upstreamBody = JSON.stringify({ model, ...rebuilt.request });
    const result = await runAttempt(deps.fetch, upstreamBody, geminiKey, attemptBudget);
    if (result.kind !== "response") {
      all429 = false;
      continue;
    }
    const { response, text } = result;
    if (response.status !== 200) {
      if (response.status === 401 || response.status === 403) {
        await refundOnce();
        return errorResponse(503, "paused");
      }
      if (
        response.status === 404 ||
        response.status === 429 ||
        (response.status >= 500 && response.status <= 599)
      ) {
        if (response.status !== 429) all429 = false;
        continue;
      }
      all429 = false;
      await refundOnce();
      return errorResponse(502, "upstream");
    }

    let upstreamJson: unknown;
    try {
      upstreamJson = JSON.parse(text);
    } catch {
      all429 = false;
      continue;
    }
    if (
      isPlainObject(upstreamJson) &&
      upstreamJson["error"] !== undefined &&
      upstreamJson["error"] !== null
    ) {
      all429 = false;
      continue;
    }
    const reduced = reduceResponse(upstreamJson);
    if (reduced === null || !hasUsableChoice(reduced)) {
      all429 = false;
      continue;
    }
    return jsonResponse(200, reduced);
  }

  await refundOnce();
  if (attempts > 0 && all429) return errorResponse(503, "paused");
  return errorResponse(502, "upstream");
}
