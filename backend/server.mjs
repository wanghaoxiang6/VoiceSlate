import { mkdirSync, existsSync, readFileSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { DatabaseSync } from "node:sqlite";
import { betterAuth } from "better-auth";
import { getMigrations } from "better-auth/db/migration";
import { bearer } from "better-auth/plugins";
import { toNodeHandler } from "better-auth/node";
import Stripe from "stripe";

const __dirname = dirname(fileURLToPath(import.meta.url));
const projectRoot = resolve(__dirname, "..");
const backendDataDir = resolve(
  process.env.VOICE_SLATE_BACKEND_DATA_DIR || join(projectRoot, "backend-data"),
);
mkdirSync(backendDataDir, { recursive: true });

const dbPath = resolve(
  process.env.VOICE_SLATE_BACKEND_DB_PATH || join(backendDataDir, "voiceslate-cloud.db"),
);
const secretPath = resolve(
  process.env.VOICE_SLATE_BACKEND_SECRET_PATH || join(backendDataDir, "better-auth-secret.txt"),
);
const host = process.env.VOICE_SLATE_BACKEND_HOST || "127.0.0.1";
const port = Number(process.env.VOICE_SLATE_BACKEND_PORT || "8788");
const baseUrl =
  process.env.VOICE_SLATE_BACKEND_URL || `http://${host === "0.0.0.0" ? "127.0.0.1" : host}:${port}`;

const FREE_PLAN = {
  sttSecondsLimit: 30 * 60,
  sttCharsLimit: 36_000,
  trialDaysLimit: 7,
  llmTokensLimit: 200_000,
};

const PRO_PLAN = {
  sttSecondsLimit: 10 * 60 * 60,
  sttCharsLimit: null,
  trialDaysLimit: null,
  llmTokensLimit: 2_000_000,
};

const SCENE_PACKS = [
  {
    id: "codex-engineer",
    name: "Codex Engineer",
    description: "Turn rough requirements into a code-first prompt for Codex.",
    category: "prompt",
    promptTemplate:
      "You are Codex. Rewrite the user's rough request into a concrete engineering task with constraints, validation steps, and expected output format.",
    dictionaryTerms: [
      { word: "refactor" },
      { word: "regression" },
      { word: "acceptance criteria" },
    ],
    isPro: false,
  },
  {
    id: "pm-brief",
    name: "PM Brief",
    description: "Organize a spoken idea into product goals, user value, and risks.",
    category: "prompt",
    promptTemplate:
      "Rewrite the user's rough product request into a PM-ready brief with goals, scope, edge cases, and rollout notes.",
    dictionaryTerms: [
      { word: "scope" },
      { word: "rollout" },
      { word: "success metric" },
    ],
    isPro: true,
  },
];

const VOLCENGINE_FLASH_ENDPOINT =
  "https://openspeech.bytedance.com/api/v3/auc/bigmodel/recognize/flash";
const VOLCENGINE_FLASH_RESOURCE_ID = "volc.bigasr.auc_turbo";
const VOLCENGINE_STANDARD_SUBMIT_ENDPOINT =
  "https://openspeech.bytedance.com/api/v3/auc/bigmodel/submit";
const VOLCENGINE_STANDARD_QUERY_ENDPOINT =
  "https://openspeech.bytedance.com/api/v3/auc/bigmodel/query";
const VOLCENGINE_STANDARD_RESOURCE_ID = "volc.seedasr.auc";

function appDataDir() {
  return (
    process.env.APPDATA ||
    (process.env.USERPROFILE ? join(process.env.USERPROFILE, "AppData", "Roaming") : "")
  );
}

function loadLocalDesktopConfig() {
  const candidates = [
    process.env.VOICE_SLATE_SETTINGS_PATH,
    appDataDir() ? join(appDataDir(), "com.voiceslate.app", "settings.json") : "",
    appDataDir() ? join(appDataDir(), "com.opentypeless.app", "settings.json") : "",
  ].filter(Boolean);

  for (const settingsPath of candidates) {
    try {
      if (!existsSync(settingsPath)) continue;
      const parsed = JSON.parse(readFileSync(settingsPath, "utf8"));
      if (parsed?.app_config) return parsed.app_config;
    } catch {
      // Ignore malformed legacy settings and continue to the next candidate.
    }
  }
  return {};
}

function getManagedLlmConfig() {
  const local = loadLocalDesktopConfig();
  return {
    apiKey: process.env.CLOUD_LLM_API_KEY?.trim() || local.llm_api_key?.trim() || "",
    baseUrl: process.env.CLOUD_LLM_BASE_URL?.trim() || local.llm_base_url?.trim() || "",
    model: process.env.CLOUD_LLM_MODEL?.trim() || local.llm_model?.trim() || "",
  };
}

function getManagedSttConfig() {
  const local = loadLocalDesktopConfig();
  return {
    provider: process.env.CLOUD_STT_PROVIDER?.trim() || local.stt_provider?.trim() || "",
    apiKey: process.env.CLOUD_STT_API_KEY?.trim() || local.stt_api_key?.trim() || "",
    baseUrl: process.env.CLOUD_STT_BASE_URL?.trim() || "",
    path: process.env.CLOUD_STT_TRANSCRIPTION_PATH?.trim() || "/audio/transcriptions",
  };
}

async function readMultipartAudio(req, raw) {
  const contentType = req.headers["content-type"];
  if (!contentType?.includes("multipart/form-data")) {
    return raw;
  }

  const request = new Request("http://voiceslate.local/upload", {
    method: "POST",
    headers: { "Content-Type": contentType },
    body: raw,
  });
  const form = await request.formData();
  const file = form.get("audio") || form.get("file");
  if (!file || typeof file.arrayBuffer !== "function") {
    throw new Error("No audio file found in multipart request");
  }
  return Buffer.from(await file.arrayBuffer());
}

function extractVolcengineText(value) {
  const direct = value?.result?.text;
  if (typeof direct === "string" && direct.trim()) return direct.trim();
  const utterances = value?.result?.utterances;
  if (!Array.isArray(utterances)) return "";
  return utterances
    .map((item) => (typeof item?.text === "string" ? item.text.trim() : ""))
    .filter(Boolean)
    .join(" ")
    .trim();
}

function volcengineAuthHeaders(apiKey) {
  const trimmed = String(apiKey || "").trim();
  if (!trimmed) {
    throw new Error("Volcengine ASR key is empty");
  }

  const separator = trimmed.includes(":") ? ":" : trimmed.includes("|") ? "|" : "";
  if (!separator) {
    return { "X-Api-Key": trimmed };
  }

  const [appKey, accessKey] = trimmed.split(separator, 2).map((part) => part.trim());
  if (!appKey || !accessKey) {
    throw new Error("Volcengine ASR old-console credentials must be app_key:access_key");
  }
  return {
    "X-Api-App-Key": appKey,
    "X-Api-Access-Key": accessKey,
  };
}

async function transcribeWithVolcengineFlash(apiKey, wavData) {
  const body = {
    user: { uid: "voiceslate-android" },
    audio: {
      data: Buffer.from(wavData).toString("base64"),
      format: "wav",
    },
    request: {
      model_name: "bigmodel",
      enable_itn: true,
      enable_punc: true,
      enable_ddc: true,
    },
  };

  const upstream = await fetch(VOLCENGINE_FLASH_ENDPOINT, {
    method: "POST",
    headers: {
      "Content-Type": "application/json",
      ...volcengineAuthHeaders(apiKey),
      "X-Api-Resource-Id": VOLCENGINE_FLASH_RESOURCE_ID,
      "X-Api-Request-Id": crypto.randomUUID(),
      "X-Api-Sequence": "-1",
    },
    body: JSON.stringify(body),
    signal: AbortSignal.timeout(25_000),
  });

  const apiStatus = upstream.headers.get("X-Api-Status-Code") || "";
  const apiMessage = upstream.headers.get("X-Api-Message") || "";
  const data = await upstream.json().catch(() => null);
  if (!upstream.ok || (apiStatus && apiStatus !== "20000000")) {
    throw new Error(`Volcengine Flash ASR failed (${upstream.status}/${apiStatus}): ${apiMessage}`);
  }
  return extractVolcengineText(data);
}

async function transcribeWithVolcengineStandard(apiKey, wavData) {
  const requestId = crypto.randomUUID();
  const submitBody = {
    user: { uid: "voiceslate-android" },
    audio: {
      data: Buffer.from(wavData).toString("base64"),
      format: "wav",
    },
    request: {
      model_name: "bigmodel",
      enable_itn: true,
      enable_punc: true,
      enable_ddc: true,
      enable_speaker_info: false,
      enable_channel_split: false,
      show_utterances: false,
      vad_segment: false,
      sensitive_words_filter: "",
    },
  };

  const submit = await fetch(VOLCENGINE_STANDARD_SUBMIT_ENDPOINT, {
    method: "POST",
    headers: {
      "Content-Type": "application/json",
      ...volcengineAuthHeaders(apiKey),
      "X-Api-Resource-Id": VOLCENGINE_STANDARD_RESOURCE_ID,
      "X-Api-Request-Id": requestId,
      "X-Api-Sequence": "-1",
    },
    body: JSON.stringify(submitBody),
    signal: AbortSignal.timeout(20_000),
  });
  const submitStatus = submit.headers.get("X-Api-Status-Code") || "";
  const submitMessage = submit.headers.get("X-Api-Message") || "";
  const submitData = await submit.json().catch(() => null);
  if (!submit.ok || (submitStatus && submitStatus !== "20000000")) {
    throw new Error(`Volcengine Standard ASR submit failed (${submit.status}/${submitStatus}): ${submitMessage}`);
  }

  const taskId = submitData?.id || submitData?.task_id || requestId;
  for (let index = 0; index < 90; index += 1) {
    await new Promise((resolvePromise) => setTimeout(resolvePromise, 500));
    const query = await fetch(VOLCENGINE_STANDARD_QUERY_ENDPOINT, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        ...volcengineAuthHeaders(apiKey),
        "X-Api-Resource-Id": VOLCENGINE_STANDARD_RESOURCE_ID,
        "X-Api-Request-Id": requestId,
        "X-Api-Sequence": "-1",
      },
      body: JSON.stringify({ id: taskId }),
      signal: AbortSignal.timeout(15_000),
    });
    const queryStatus = query.headers.get("X-Api-Status-Code") || "";
    if (!query.ok || (queryStatus && queryStatus !== "20000000")) {
      continue;
    }
    const queryData = await query.json().catch(() => null);
    const text = extractVolcengineText(queryData);
    if (text) return text;
  }
  return "";
}

function loadOrCreateSecret() {
  if (process.env.BETTER_AUTH_SECRET?.trim()) {
    return process.env.BETTER_AUTH_SECRET.trim();
  }

  if (existsSync(secretPath)) {
    const persisted = readFileSync(secretPath, "utf8").trim();
    if (persisted.length >= 32) {
      return persisted;
    }
  }

  const generated = Array.from(crypto.getRandomValues(new Uint8Array(48)))
    .map((value) => value.toString(16).padStart(2, "0"))
    .join("");
  writeFileSync(secretPath, generated, "utf8");
  return generated;
}

function normalizeOrigin(origin) {
  if (!origin) return null;
  try {
    return new URL(origin).origin;
  } catch {
    return origin;
  }
}

function isAllowedOrigin(origin) {
  if (!origin) return false;
  if (origin === "tauri://localhost") return true;
  if (origin === "http://tauri.localhost" || origin === "https://tauri.localhost") return true;
  try {
    const { protocol, hostname } = new URL(origin);
    if (!["http:", "https:"].includes(protocol)) return false;
    return hostname === "127.0.0.1" || hostname === "localhost" || hostname === "tauri.localhost";
  } catch {
    return false;
  }
}

function setCorsHeaders(req, res) {
  const requestOrigin = normalizeOrigin(req.headers.origin);
  const allowedOrigin = isAllowedOrigin(requestOrigin) ? requestOrigin : baseUrl;
  res.setHeader("Access-Control-Allow-Origin", allowedOrigin);
  res.setHeader("Vary", "Origin");
  res.setHeader("Access-Control-Allow-Credentials", "true");
  res.setHeader(
    "Access-Control-Allow-Headers",
    "Content-Type, Authorization, X-Requested-With",
  );
  res.setHeader("Access-Control-Allow-Methods", "GET,POST,PUT,PATCH,DELETE,OPTIONS");
  res.setHeader(
    "Access-Control-Expose-Headers",
    "set-auth-token, content-type, authorization",
  );
}

function sendJson(req, res, status, body) {
  setCorsHeaders(req, res);
  res.statusCode = status;
  res.setHeader("Content-Type", "application/json; charset=utf-8");
  res.end(JSON.stringify(body));
}

function sendHtml(req, res, status, html) {
  setCorsHeaders(req, res);
  res.statusCode = status;
  res.setHeader("Content-Type", "text/html; charset=utf-8");
  res.end(html);
}

function redirect(req, res, location, status = 302) {
  setCorsHeaders(req, res);
  res.statusCode = status;
  res.setHeader("Location", location);
  res.end();
}

async function readJsonBody(req) {
  const chunks = [];
  for await (const chunk of req) {
    chunks.push(Buffer.isBuffer(chunk) ? chunk : Buffer.from(chunk));
  }
  const raw = Buffer.concat(chunks).toString("utf8").trim();
  if (!raw) return {};
  return JSON.parse(raw);
}

async function readRawBody(req) {
  const chunks = [];
  for await (const chunk of req) {
    chunks.push(Buffer.isBuffer(chunk) ? chunk : Buffer.from(chunk));
  }
  return Buffer.concat(chunks);
}

function parseCookies(cookieHeader = "") {
  const map = new Map();
  cookieHeader.split(";").forEach((entry) => {
    const [rawKey, ...rest] = entry.trim().split("=");
    if (!rawKey) return;
    map.set(rawKey, rest.join("="));
  });
  return map;
}

function nodeHeadersToWebHeaders(req) {
  const headers = new Headers();
  for (const [key, value] of Object.entries(req.headers)) {
    if (Array.isArray(value)) {
      value.forEach((item) => headers.append(key, item));
    } else if (value !== undefined) {
      headers.set(key, value);
    }
  }
  return headers;
}

function getStripeClient() {
  const key = process.env.STRIPE_SECRET_KEY?.trim();
  return key ? new Stripe(key) : null;
}

function ensureSupportTables(db) {
  db.exec(`
    PRAGMA journal_mode = WAL;
    CREATE TABLE IF NOT EXISTS voiceslate_subscriptions (
      user_id TEXT PRIMARY KEY,
      plan TEXT NOT NULL DEFAULT 'free',
      subscription_end TEXT,
      stripe_customer_id TEXT,
      stripe_subscription_id TEXT,
      stt_seconds_used INTEGER NOT NULL DEFAULT 0,
      stt_chars_used INTEGER NOT NULL DEFAULT 0,
      trial_started_at TEXT,
      llm_tokens_used INTEGER NOT NULL DEFAULT 0,
      updated_at TEXT NOT NULL
    );
    CREATE TABLE IF NOT EXISTS voiceslate_backups (
      user_id TEXT PRIMARY KEY,
      history_json TEXT,
      dictionary_json TEXT,
      settings_json TEXT,
      updated_at TEXT NOT NULL
    );
    CREATE TABLE IF NOT EXISTS voiceslate_sync_snapshots (
      user_id TEXT PRIMARY KEY,
      version INTEGER NOT NULL DEFAULT 1,
      snapshot_json TEXT NOT NULL,
      updated_at TEXT NOT NULL
    );
  `);

  ensureColumn(db, "voiceslate_subscriptions", "stt_chars_used", "INTEGER NOT NULL DEFAULT 0");
  ensureColumn(db, "voiceslate_subscriptions", "trial_started_at", "TEXT");
}

function ensureColumn(db, table, column, definition) {
  const columns = db.prepare(`PRAGMA table_info(${table})`).all();
  if (columns.some((item) => item.name === column)) return;
  db.exec(`ALTER TABLE ${table} ADD COLUMN ${column} ${definition}`);
}

function nowIso() {
  return new Date().toISOString();
}

function getPlanLimits(plan) {
  return plan === "pro" ? PRO_PLAN : FREE_PLAN;
}

function ensureSubscriptionRecord(db, userId) {
  const row = db
    .prepare(
      `SELECT user_id, plan, subscription_end, stripe_customer_id, stripe_subscription_id,
              stt_seconds_used, stt_chars_used, trial_started_at, llm_tokens_used, updated_at
         FROM voiceslate_subscriptions
        WHERE user_id = ?`,
    )
    .get(userId);

  if (row) {
    return row;
  }

  const inserted = {
    user_id: userId,
    plan: "free",
    subscription_end: null,
    stripe_customer_id: null,
    stripe_subscription_id: null,
    stt_seconds_used: 0,
    stt_chars_used: 0,
    trial_started_at: null,
    llm_tokens_used: 0,
    updated_at: nowIso(),
  };
  db.prepare(
    `INSERT INTO voiceslate_subscriptions
     (user_id, plan, subscription_end, stripe_customer_id, stripe_subscription_id, stt_seconds_used, stt_chars_used, trial_started_at, llm_tokens_used, updated_at)
     VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)`,
  ).run(
    inserted.user_id,
    inserted.plan,
    inserted.subscription_end,
    inserted.stripe_customer_id,
    inserted.stripe_subscription_id,
    inserted.stt_seconds_used,
    inserted.stt_chars_used,
    inserted.trial_started_at,
    inserted.llm_tokens_used,
    inserted.updated_at,
  );
  return inserted;
}

function serializeSubscription(row) {
  const limits = getPlanLimits(row.plan);
  const trialStartedAt = row.trial_started_at || null;
  const trialEndsAt =
    trialStartedAt && limits.trialDaysLimit
      ? new Date(Date.parse(trialStartedAt) + limits.trialDaysLimit * 24 * 60 * 60 * 1000).toISOString()
      : null;
  const trialExpired = Boolean(trialEndsAt && Date.now() >= Date.parse(trialEndsAt));
  const sttCharsUsed = Number(row.stt_chars_used || 0);
  const sttCharsLimit = limits.sttCharsLimit;
  const sttTrialAvailable =
    row.plan === "pro" ||
    (!trialExpired && (sttCharsLimit === null || sttCharsUsed < sttCharsLimit));

  return {
    plan: row.plan === "pro" ? "pro" : "free",
    subscriptionEnd: row.subscription_end || null,
    sttSecondsUsed: Number(row.stt_seconds_used || 0),
    sttSecondsLimit: limits.sttSecondsLimit,
    sttCharsUsed,
    sttCharsLimit,
    trialStartedAt,
    trialEndsAt,
    trialDaysLimit: limits.trialDaysLimit,
    sttTrialAvailable,
    llmTokensUsed: Number(row.llm_tokens_used || 0),
    llmTokensLimit: limits.llmTokensLimit,
  };
}

function checkSttTrialAccess(row) {
  if (row.plan === "pro") return { ok: true };

  const limits = getPlanLimits(row.plan);
  const charsUsed = Number(row.stt_chars_used || 0);
  if (limits.sttCharsLimit !== null && charsUsed >= limits.sttCharsLimit) {
    return {
      ok: false,
      error: `Free trial limit reached: ${limits.sttCharsLimit.toLocaleString("en-US")} characters used.`,
    };
  }

  if (row.trial_started_at && limits.trialDaysLimit) {
    const trialEndsAt =
      Date.parse(row.trial_started_at) + limits.trialDaysLimit * 24 * 60 * 60 * 1000;
    if (Date.now() >= trialEndsAt) {
      return {
        ok: false,
        error: `Free trial expired after ${limits.trialDaysLimit} days.`,
      };
    }
  }

  return { ok: true };
}

function recordSttUsage(userId, text, audioBytes) {
  const chars = Array.from(String(text || "")).length;
  const estimatedSeconds = Math.max(1, Math.round(Number(audioBytes || 0) / 32_000));
  const now = nowIso();
  db.prepare(
    `UPDATE voiceslate_subscriptions
        SET stt_chars_used = stt_chars_used + ?,
            stt_seconds_used = stt_seconds_used + ?,
            trial_started_at = COALESCE(trial_started_at, ?),
            updated_at = ?
      WHERE user_id = ?`,
  ).run(chars, estimatedSeconds, now, now, userId);
}

function requireStripeConfig() {
  const stripe = getStripeClient();
  const priceId = process.env.STRIPE_PRO_PRICE_ID?.trim();
  if (!stripe || !priceId) {
    return null;
  }
  return { stripe, priceId };
}

function renderSetupRequiredPage(title, description) {
  return `<!doctype html>
  <html lang="en">
    <head>
      <meta charset="utf-8" />
      <meta name="viewport" content="width=device-width, initial-scale=1" />
      <title>${title}</title>
      <style>
        body { font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif; background: #f6f7fb; color: #182131; margin: 0; }
        .card { max-width: 560px; margin: 12vh auto; background: #fff; border-radius: 24px; padding: 32px; box-shadow: 0 18px 45px rgba(17, 24, 39, 0.08); }
        h1 { font-size: 28px; margin: 0 0 12px; }
        p { line-height: 1.6; color: #52607a; }
        code { background: #eef2ff; padding: 2px 6px; border-radius: 8px; }
      </style>
    </head>
    <body>
      <div class="card">
        <h1>${title}</h1>
        <p>${description}</p>
        <p>Set <code>STRIPE_SECRET_KEY</code> and <code>STRIPE_PRO_PRICE_ID</code> on the backend when you're ready to accept real payments.</p>
      </div>
    </body>
  </html>`;
}

const db = new DatabaseSync(dbPath);
ensureSupportTables(db);

const auth = betterAuth({
  appName: "VoiceSlate",
  baseURL: baseUrl,
  secret: loadOrCreateSecret(),
  database: db,
  trustedOrigins: [
    "http://localhost:*",
    "http://127.0.0.1:*",
    "http://tauri.localhost",
    "https://tauri.localhost",
    "tauri://localhost",
  ],
  emailAndPassword: {
    enabled: true,
  },
  socialProviders: {
    ...(process.env.GITHUB_CLIENT_ID && process.env.GITHUB_CLIENT_SECRET
      ? {
          github: {
            clientId: process.env.GITHUB_CLIENT_ID,
            clientSecret: process.env.GITHUB_CLIENT_SECRET,
          },
        }
      : {}),
    ...(process.env.GOOGLE_CLIENT_ID && process.env.GOOGLE_CLIENT_SECRET
      ? {
          google: {
            clientId: process.env.GOOGLE_CLIENT_ID,
            clientSecret: process.env.GOOGLE_CLIENT_SECRET,
          },
        }
      : {}),
  },
  rateLimit: {
    enabled: false,
  },
  plugins: [bearer()],
});

const { runMigrations } = await getMigrations({
  ...auth.options,
  database: db,
});
await runMigrations();

const authHandler = toNodeHandler(auth);

async function resolveSession(req) {
  try {
    return await auth.api.getSession({
      headers: nodeHeadersToWebHeaders(req),
    });
  } catch {
    return null;
  }
}

async function handleDesktopOAuth(req, res, url) {
  const provider = url.searchParams.get("provider");
  const callbackURL = url.searchParams.get("callbackURL");
  if (!provider || !callbackURL) {
    sendJson(req, res, 400, { error: "provider and callbackURL are required" });
    return;
  }

  try {
    const response = await auth.api.signInSocial({
      body: {
        provider,
        callbackURL,
        disableRedirect: true,
      },
      headers: nodeHeadersToWebHeaders(req),
    });

    if (!response?.url) {
      sendJson(req, res, 502, { error: "OAuth provider did not return a redirect URL" });
      return;
    }

    redirect(req, res, response.url);
  } catch (error) {
    sendJson(req, res, 500, {
      error: error instanceof Error ? error.message : "Failed to start OAuth flow",
    });
  }
}

async function handleDesktopAuthCallback(req, res, url) {
  const cookieHeader = req.headers.cookie || "";
  const cookies = parseCookies(cookieHeader);
  const signedToken = url.searchParams.get("token") || cookies.get("better-auth.session_token");
  const state = url.searchParams.get("state") || "";

  if (!signedToken) {
    sendHtml(
      req,
      res,
      400,
      renderSetupRequiredPage(
        "Authentication incomplete",
        "VoiceSlate received the OAuth callback, but no session token was available yet. Please return to the app and try again.",
      ),
    );
    return;
  }

  const deepLink = `voiceslate://auth/callback?token=${encodeURIComponent(signedToken)}&state=${encodeURIComponent(state)}`;
  redirect(req, res, deepLink);
}

async function handleCheckoutSuccess(req, res) {
  redirect(req, res, "voiceslate://checkout/success");
}

async function handleSubscriptionStatus(req, res) {
  const session = await resolveSession(req);
  if (!session?.user?.id) {
    sendJson(req, res, 200, {
      plan: "free",
      subscriptionEnd: null,
      sttSecondsUsed: 0,
      sttSecondsLimit: FREE_PLAN.sttSecondsLimit,
      sttCharsUsed: 0,
      sttCharsLimit: FREE_PLAN.sttCharsLimit,
      trialStartedAt: null,
      trialEndsAt: null,
      trialDaysLimit: FREE_PLAN.trialDaysLimit,
      sttTrialAvailable: false,
      llmTokensUsed: 0,
      llmTokensLimit: FREE_PLAN.llmTokensLimit,
    });
    return;
  }

  const subscription = ensureSubscriptionRecord(db, session.user.id);
  sendJson(req, res, 200, serializeSubscription(subscription));
}

async function requireUser(req, res) {
  const session = await resolveSession(req);
  if (!session?.user?.id) {
    sendJson(req, res, 401, { error: "Authentication required" });
    return null;
  }
  return session;
}

async function handleCheckoutCreate(req, res) {
  const session = await requireUser(req, res);
  if (!session) return;

  const stripeConfig = requireStripeConfig();
  if (!stripeConfig) {
    sendJson(req, res, 200, {
      url: `${baseUrl}/billing/setup-required`,
    });
    return;
  }

  const record = ensureSubscriptionRecord(db, session.user.id);
  let customerId = record.stripe_customer_id;

  if (!customerId) {
    const customer = await stripeConfig.stripe.customers.create({
      email: session.user.email,
      name: session.user.name || undefined,
      metadata: {
        voiceslateUserId: session.user.id,
      },
    });
    customerId = customer.id;
    db.prepare(
      `UPDATE voiceslate_subscriptions
          SET stripe_customer_id = ?, updated_at = ?
        WHERE user_id = ?`,
    ).run(customerId, nowIso(), session.user.id);
  }

  const checkout = await stripeConfig.stripe.checkout.sessions.create({
    mode: "subscription",
    customer: customerId,
    line_items: [
      {
        price: stripeConfig.priceId,
        quantity: 1,
      },
    ],
    success_url: `${baseUrl}/checkout/success`,
    cancel_url: `${baseUrl}/billing/cancelled`,
    metadata: {
      voiceslateUserId: session.user.id,
      origin: "desktop",
    },
  });

  sendJson(req, res, 200, { url: checkout.url });
}

async function handlePortalCreate(req, res) {
  const session = await requireUser(req, res);
  if (!session) return;

  const stripeConfig = requireStripeConfig();
  if (!stripeConfig) {
    sendJson(req, res, 200, {
      url: `${baseUrl}/billing/setup-required`,
    });
    return;
  }

  const record = ensureSubscriptionRecord(db, session.user.id);
  if (!record.stripe_customer_id) {
    sendJson(req, res, 400, { error: "No billing profile has been created yet" });
    return;
  }

  const portal = await stripeConfig.stripe.billingPortal.sessions.create({
    customer: record.stripe_customer_id,
    return_url: `${baseUrl}/checkout/success`,
  });

  sendJson(req, res, 200, { url: portal.url });
}

async function handleBackupUpload(req, res) {
  const session = await requireUser(req, res);
  if (!session) return;

  const body = await readJsonBody(req);
  db.prepare(
    `INSERT INTO voiceslate_backups (user_id, history_json, dictionary_json, settings_json, updated_at)
     VALUES (?, ?, ?, ?, ?)
     ON CONFLICT(user_id) DO UPDATE SET
       history_json = excluded.history_json,
       dictionary_json = excluded.dictionary_json,
       settings_json = excluded.settings_json,
       updated_at = excluded.updated_at`,
  ).run(
    session.user.id,
    body.history === undefined ? null : JSON.stringify(body.history),
    body.dictionary === undefined ? null : JSON.stringify(body.dictionary),
    body.settings === undefined ? null : JSON.stringify(body.settings),
    nowIso(),
  );

  sendJson(req, res, 200, { success: true });
}

async function handleBackupDownload(req, res) {
  const session = await requireUser(req, res);
  if (!session) return;

  const row = db
    .prepare(
      `SELECT history_json, dictionary_json, settings_json
         FROM voiceslate_backups
        WHERE user_id = ?`,
    )
    .get(session.user.id);

  sendJson(req, res, 200, {
    history: row?.history_json ? JSON.parse(row.history_json) : undefined,
    dictionary: row?.dictionary_json ? JSON.parse(row.dictionary_json) : undefined,
    settings: row?.settings_json ? JSON.parse(row.settings_json) : undefined,
  });
}

async function handleSyncSnapshotUpload(req, res) {
  const session = await requireUser(req, res);
  if (!session) return;

  const body = await readJsonBody(req);
  const version = Number(body.version || 1);
  db.prepare(
    `INSERT INTO voiceslate_sync_snapshots (user_id, version, snapshot_json, updated_at)
     VALUES (?, ?, ?, ?)
     ON CONFLICT(user_id) DO UPDATE SET
       version = excluded.version,
       snapshot_json = excluded.snapshot_json,
       updated_at = excluded.updated_at`,
  ).run(session.user.id, version, JSON.stringify(body), nowIso());

  sendJson(req, res, 200, { success: true });
}

async function handleSyncSnapshotDownload(req, res) {
  const session = await requireUser(req, res);
  if (!session) return;

  const row = db
    .prepare(
      `SELECT version, snapshot_json, updated_at
         FROM voiceslate_sync_snapshots
        WHERE user_id = ?`,
    )
    .get(session.user.id);

  sendJson(req, res, 200, {
    version: row?.version || 1,
    updatedAt: row?.updated_at || null,
    snapshot: row?.snapshot_json ? JSON.parse(row.snapshot_json) : null,
  });
}

async function handleScenes(req, res) {
  sendJson(req, res, 200, SCENE_PACKS);
}

async function handleProxyLlm(req, res) {
  const { apiKey, baseUrl: base, model } = getManagedLlmConfig();
  if (!apiKey || !base || !model) {
    sendJson(req, res, 503, { error: "Managed LLM proxy is not configured" });
    return;
  }

  const body = await readJsonBody(req);
  const upstream = await fetch(`${base.replace(/\/$/, "")}/chat/completions`, {
    method: "POST",
    headers: {
      Authorization: `Bearer ${apiKey}`,
      "Content-Type": "application/json",
    },
    body: JSON.stringify({
      model,
      messages: body.messages || [],
    }),
  });

  const data = await upstream.json().catch(() => null);
  if (!upstream.ok || !data) {
    sendJson(req, res, upstream.status || 502, {
      error: data?.error?.message || "Managed LLM proxy request failed",
    });
    return;
  }

  sendJson(req, res, 200, {
    text: data.choices?.[0]?.message?.content || "",
  });
}

async function handleProxyStt(req, res) {
  const session = await requireUser(req, res);
  if (!session) return;

  const subscription = ensureSubscriptionRecord(db, session.user.id);
  const trialAccess = checkSttTrialAccess(subscription);
  if (!trialAccess.ok) {
    sendJson(req, res, 403, { error: trialAccess.error });
    return;
  }

  const { provider, apiKey, baseUrl: base, path } = getManagedSttConfig();
  if (!apiKey) {
    sendJson(req, res, 503, { error: "Managed STT proxy is not configured" });
    return;
  }

  const raw = await readRawBody(req);
  if (provider === "volcengine-flash" || provider === "volcengine-standard") {
    try {
      const audio = await readMultipartAudio(req, raw);
      const text =
        provider === "volcengine-flash"
          ? await transcribeWithVolcengineFlash(apiKey, audio)
          : await transcribeWithVolcengineStandard(apiKey, audio);
      recordSttUsage(session.user.id, text, audio.length);
      sendJson(req, res, 200, { text });
    } catch (error) {
      sendJson(req, res, 502, {
        error: error instanceof Error ? error.message : "Managed STT proxy request failed",
      });
    }
    return;
  }

  if (!base) {
    sendJson(req, res, 503, { error: "Managed STT proxy base URL is not configured" });
    return;
  }

  const contentType = req.headers["content-type"];
  const upstream = await fetch(`${base.replace(/\/$/, "")}${path}`, {
    method: "POST",
    headers: {
      Authorization: `Bearer ${apiKey}`,
      ...(contentType ? { "Content-Type": contentType } : {}),
    },
    body: raw,
  });

  const data = await upstream.json().catch(() => null);
  if (!upstream.ok || !data) {
    sendJson(req, res, upstream.status || 502, {
      error: data?.error?.message || "Managed STT proxy request failed",
    });
    return;
  }

  const text = data.text || data.result?.text || "";
  recordSttUsage(session.user.id, text, raw.length);
  sendJson(req, res, 200, { text });
}

function routeNotFound(req, res) {
  sendJson(req, res, 404, { error: "Not found" });
}

const server = createServer(async (req, res) => {
  try {
    if (!req.url || !req.method) {
      routeNotFound(req, res);
      return;
    }

    if (req.method === "OPTIONS") {
      setCorsHeaders(req, res);
      res.statusCode = 204;
      res.end();
      return;
    }

    const url = new URL(req.url, baseUrl);
    const pathname = url.pathname;

    if (pathname === "/health") {
      sendJson(req, res, 200, { ok: true, baseUrl, dbPath });
      return;
    }

    if (pathname === "/billing/setup-required") {
      sendHtml(
        req,
        res,
        200,
        renderSetupRequiredPage(
          "Billing isn't configured yet",
          "The desktop app is ready for real checkout and customer portal flows, but this backend still needs Stripe credentials before it can sell Pro subscriptions.",
        ),
      );
      return;
    }

    if (pathname === "/billing/cancelled") {
      sendHtml(
        req,
        res,
        200,
        renderSetupRequiredPage(
          "Checkout cancelled",
          "No changes were made to the subscription. You can close this page and return to VoiceSlate.",
        ),
      );
      return;
    }

    if (pathname === "/api/auth/desktop-oauth" && req.method === "GET") {
      await handleDesktopOAuth(req, res, url);
      return;
    }

    if (pathname === "/auth/callback" && req.method === "GET") {
      await handleDesktopAuthCallback(req, res, url);
      return;
    }

    if (pathname === "/checkout/success" && req.method === "GET") {
      await handleCheckoutSuccess(req, res);
      return;
    }

    if (pathname === "/api/subscription/status" && req.method === "GET") {
      await handleSubscriptionStatus(req, res);
      return;
    }

    if (pathname === "/api/checkout/create" && req.method === "POST") {
      await handleCheckoutCreate(req, res);
      return;
    }

    if (pathname === "/api/subscription/portal" && req.method === "POST") {
      await handlePortalCreate(req, res);
      return;
    }

    if (pathname === "/api/backup/upload" && req.method === "POST") {
      await handleBackupUpload(req, res);
      return;
    }

    if (pathname === "/api/backup/download" && req.method === "GET") {
      await handleBackupDownload(req, res);
      return;
    }

    if (pathname === "/api/sync/snapshot" && req.method === "POST") {
      await handleSyncSnapshotUpload(req, res);
      return;
    }

    if (pathname === "/api/sync/snapshot" && req.method === "GET") {
      await handleSyncSnapshotDownload(req, res);
      return;
    }

    if (pathname === "/api/scenes" && req.method === "GET") {
      await handleScenes(req, res);
      return;
    }

    if (pathname === "/api/proxy/llm" && req.method === "POST") {
      await handleProxyLlm(req, res);
      return;
    }

    if (pathname === "/api/proxy/stt" && req.method === "POST") {
      await handleProxyStt(req, res);
      return;
    }

    if (pathname.startsWith("/api/auth/")) {
      setCorsHeaders(req, res);
      await authHandler(req, res);
      return;
    }

    routeNotFound(req, res);
  } catch (error) {
    console.error("[voiceslate-cloud] unhandled request error:", error);
    sendJson(req, res, 500, {
      error: error instanceof Error ? error.message : "Internal server error",
    });
  }
});

server.listen(port, host, () => {
  console.log(`[voiceslate-cloud] listening on ${baseUrl}`);
  console.log(`[voiceslate-cloud] database: ${dbPath}`);
});
