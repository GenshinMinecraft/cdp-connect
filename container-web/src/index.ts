import { Container, getContainer, switchPort } from "@cloudflare/containers";
import { DurableObject } from "cloudflare:workers";
import { Hono } from "hono";

export class MyContainer extends Container<Env> {
	defaultPort = 6080;
	requiredPorts = [6080, 9222];
	sleepAfter = "15m";
	enableInternet = true;

	override onStart() {
		console.log("Browser container started");
	}

	override onStop(params: { exitCode: number; reason: "exit" | "runtime_signal" }) {
		console.log("Browser container stopped", params);
	}

	override onError(error: unknown) {
		console.log("Browser container error:", error);
	}
}

type ManagedInstanceRecord = {
	instance: string;
	proxy: string | null;
	createdAt: string;
	updatedAt: string;
};

type RegistryUpsertPayload = {
	proxy?: string | null;
	upsert?: boolean;
};

const REGISTRY_OBJECT_NAME = "instance-registry";
const REGISTRY_KEY_PREFIX = "instance:";

export class InstanceRegistry extends DurableObject<Env> {
	private key(instance: string): string {
		return `${REGISTRY_KEY_PREFIX}${instance}`;
	}

	private async getRecord(instance: string): Promise<ManagedInstanceRecord | null> {
		const value = await this.ctx.storage.get<ManagedInstanceRecord>(this.key(instance));
		return value ?? null;
	}

	private async putRecord(record: ManagedInstanceRecord): Promise<void> {
		await this.ctx.storage.put(this.key(record.instance), record);
	}

	private isProxyValid(proxy: string | null): boolean {
		return proxy === null || proxy.length <= 4096;
	}

	async fetch(request: Request): Promise<Response> {
		const url = new URL(request.url);
		const method = request.method.toUpperCase();

		if (url.pathname === "/instances" && method === "GET") {
			const limitRaw = url.searchParams.get("limit");
			let limit = 1000;
			if (limitRaw) {
				const parsed = Number.parseInt(limitRaw, 10);
				if (Number.isNaN(parsed) || parsed < 1 || parsed > 10_000) {
					return new Response("Invalid limit parameter.", { status: 400 });
				}
				limit = parsed;
			}

			const listed = await this.ctx.storage.list<ManagedInstanceRecord>({
				prefix: REGISTRY_KEY_PREFIX,
				limit,
			});
			const items = (Array.from(listed.values()) as ManagedInstanceRecord[]).sort((a, b) =>
				b.updatedAt.localeCompare(a.updatedAt),
			);
			return Response.json({ ok: true, items, count: items.length });
		}

		if (url.pathname === "/instances" && method === "POST") {
			let body: unknown;
			try {
				body = await request.json();
			} catch {
				return new Response("Invalid JSON body.", { status: 400 });
			}

			const payload = body as Partial<ManagedInstanceRecord>;
			const instance = typeof payload.instance === "string" ? payload.instance.trim() : "";
			const proxy = payload.proxy === undefined ? null : payload.proxy;
			if (!INSTANCE_ID_RE.test(instance)) {
				return new Response("Invalid instance parameter.", { status: 400 });
			}
			if (proxy !== null && typeof proxy !== "string") {
				return new Response("Invalid proxy value.", { status: 400 });
			}
			if (!this.isProxyValid(proxy)) {
				return new Response("Proxy URL is too long.", { status: 400 });
			}

			const existing = await this.getRecord(instance);
			if (existing) {
				return new Response("Instance already exists.", { status: 409 });
			}

			const now = new Date().toISOString();
			const record: ManagedInstanceRecord = {
				instance,
				proxy,
				createdAt: now,
				updatedAt: now,
			};
			await this.putRecord(record);
			return Response.json({ ok: true, item: record }, { status: 201 });
		}

		if (url.pathname.startsWith("/instances/")) {
			const instance = decodeURIComponent(url.pathname.slice("/instances/".length));
			if (!INSTANCE_ID_RE.test(instance)) {
				return new Response("Invalid instance parameter.", { status: 400 });
			}

			if (method === "GET") {
				const existing = await this.getRecord(instance);
				if (!existing) {
					return new Response("Instance not found.", { status: 404 });
				}
				return Response.json({ ok: true, item: existing });
			}

			if (method === "PUT") {
				let body: unknown;
				try {
					body = await request.json();
				} catch {
					return new Response("Invalid JSON body.", { status: 400 });
				}

				const payload = body as RegistryUpsertPayload;
				const existing = await this.getRecord(instance);
				if (!existing && payload.upsert !== true) {
					return new Response("Instance not found.", { status: 404 });
				}

				const proxyInput = payload.proxy;
				if (proxyInput !== undefined && proxyInput !== null && typeof proxyInput !== "string") {
					return new Response("Invalid proxy value.", { status: 400 });
				}

				const nextProxy =
					proxyInput === undefined ? (existing?.proxy ?? null) : proxyInput === null ? null : proxyInput;
				if (!this.isProxyValid(nextProxy)) {
					return new Response("Proxy URL is too long.", { status: 400 });
				}

				const now = new Date().toISOString();
				const record: ManagedInstanceRecord = {
					instance,
					proxy: nextProxy,
					createdAt: existing?.createdAt ?? now,
					updatedAt: now,
				};
				await this.putRecord(record);
				return Response.json({ ok: true, item: record, created: !existing }, { status: existing ? 200 : 201 });
			}

			if (method === "DELETE") {
				const existing = await this.getRecord(instance);
				if (!existing) {
					return new Response("Instance not found.", { status: 404 });
				}
				await this.ctx.storage.delete(this.key(instance));
				return Response.json({ ok: true, deleted: true, item: existing });
			}
		}

		return new Response("Not found", { status: 404 });
	}
}

const app = new Hono<{
	Bindings: AppBindings;
	Variables: {
		authToken: string;
	};
}>();

type AppBindings = Env & {
	ACCESS_TOKEN?: string;
	INSTANCE_REGISTRY: DurableObjectNamespace<InstanceRegistry>;
};

const INSTANCE_COOKIE = "browser_instance";
const AUTH_COOKIE = "browser_auth_token";
const INSTANCE_ID_RE = /^[a-zA-Z0-9][a-zA-Z0-9._:-]{0,127}$/;
const WEBVNC_PORT = 6080;
const CDP_PORT = 9222;
const CDP_BOOT_TIMEOUT_MS = 30_000;
const CDP_VERSION_RETRIES = 3;
const CDP_RETRY_DELAY_MS = 500;

app.get("/healthz", () => new Response("ok"));

function getContainerByInstance(env: AppBindings, instance: string) {
	return getContainer(env.MY_CONTAINER, instance);
}

function isWebSocketUpgrade(request: Request): boolean {
	return request.headers.get("upgrade")?.toLowerCase() === "websocket";
}

function stripPrefix(request: Request, prefix: string): Request {
	const url = new URL(request.url);
	const strippedPath = url.pathname.startsWith(prefix) ? url.pathname.slice(prefix.length) : url.pathname;
	url.pathname = strippedPath.length > 0 ? strippedPath : "/";
	return new Request(url.toString(), request);
}

function readCookie(request: Request, key: string): string | null {
	const cookie = request.headers.get("cookie");
	if (!cookie) {
		return null;
	}

	for (const part of cookie.split(";")) {
		const trimmed = part.trim();
		if (!trimmed.startsWith(`${key}=`)) {
			continue;
		}
		const value = trimmed.slice(key.length + 1);
		try {
			return decodeURIComponent(value);
		} catch {
			return value;
		}
	}
	return null;
}

function withInstanceCookie(request: Request, response: Response, instance: string): Response {
	const headers = new Headers(response.headers);
	const isHttps = new URL(request.url).protocol === "https:";
	const secure = isHttps ? "; Secure" : "";
	headers.append(
		"Set-Cookie",
		`${INSTANCE_COOKIE}=${encodeURIComponent(instance)}; Path=/; HttpOnly; SameSite=Lax${secure}`,
	);

	return new Response(response.body, {
		status: response.status,
		statusText: response.statusText,
		headers,
	});
}

function withAuthCookie(request: Request, response: Response, token: string): Response {
	const headers = new Headers(response.headers);
	const isHttps = new URL(request.url).protocol === "https:";
	const secure = isHttps ? "; Secure" : "";
	headers.append(
		"Set-Cookie",
		`${AUTH_COOKIE}=${encodeURIComponent(token)}; Path=/; HttpOnly; SameSite=Lax${secure}`,
	);

	return new Response(response.body, {
		status: response.status,
		statusText: response.statusText,
		headers,
	});
}

function getQueryParamRaw(request: Request, key: string): string | null {
	const query = new URL(request.url).search.slice(1);
	if (!query) {
		return null;
	}

	for (const pair of query.split("&")) {
		if (!pair) {
			continue;
		}
		const eqIndex = pair.indexOf("=");
		const rawKey = eqIndex === -1 ? pair : pair.slice(0, eqIndex);
		const rawValue = eqIndex === -1 ? "" : pair.slice(eqIndex + 1);

		let decodedKey = rawKey;
		try {
			decodedKey = decodeURIComponent(rawKey);
		} catch {
			// keep raw key
		}
		if (decodedKey !== key) {
			continue;
		}

		try {
			return decodeURIComponent(rawValue);
		} catch {
			return rawValue;
		}
	}
	return null;
}

function getRequestedInstance(request: Request): string | null {
	const url = new URL(request.url);
	const fromQuery = url.searchParams.get("instance");
	if (fromQuery) {
		return fromQuery;
	}
	return readCookie(request, INSTANCE_COOKIE);
}

function hasValidInstanceContext(request: Request): boolean {
	const instance = getRequestedInstance(request);
	return instance !== null && INSTANCE_ID_RE.test(instance);
}

function isNoVncStaticPath(pathname: string): boolean {
	return (
		pathname === "/vnc.html" ||
		pathname === "/vnc_lite.html" ||
		pathname === "/favicon.ico" ||
		pathname.startsWith("/app/") ||
		pathname.startsWith("/core/") ||
		pathname.startsWith("/vendor/")
	);
}

function requireInstance(request: Request): string | Response {
	const instance = getRequestedInstance(request);
	if (!instance) {
		return new Response("Missing instance parameter. Use ?instance=<browser-id>.", { status: 400 });
	}
	if (!INSTANCE_ID_RE.test(instance)) {
		return new Response("Invalid instance parameter.", { status: 400 });
	}
	return instance;
}

function getRegistryStub(env: AppBindings): DurableObjectStub {
	const namespace = env.INSTANCE_REGISTRY;
	return namespace.get(namespace.idFromName(REGISTRY_OBJECT_NAME));
}

async function callRegistry(
	env: AppBindings,
	method: "GET" | "POST" | "PUT" | "DELETE",
	path: string,
	body?: unknown,
): Promise<Response> {
	const headers = new Headers();
	if (body !== undefined) {
		headers.set("content-type", "application/json");
	}

	const req = new Request(`https://registry${path}`, {
		method,
		headers,
		body: body === undefined ? undefined : JSON.stringify(body),
	});
	return await getRegistryStub(env).fetch(req);
}

async function parseRegistryJson<T>(response: Response): Promise<T | null> {
	try {
		return (await response.json()) as T;
	} catch {
		return null;
	}
}

function normalizeProxyValue(value: unknown): string | null | undefined | Response {
	if (value === undefined) {
		return undefined;
	}
	if (value === null) {
		return null;
	}
	if (typeof value !== "string") {
		return new Response("Invalid proxy value.", { status: 400 });
	}
	if (value.length > 4096) {
		return new Response("Proxy URL is too long.", { status: 400 });
	}
	return value;
}

function buildInstanceEndpoints(request: Request, instance: string, token?: string) {
	const origin = new URL(request.url).origin;

	const initUrl = new URL(`${origin}/init`);
	initUrl.searchParams.set("instance", instance);
	if (token) {
		initUrl.searchParams.set("token", token);
	}

	const cdpJsonUrl = new URL(`${origin}/ws/json/version`);
	cdpJsonUrl.searchParams.set("instance", instance);
	if (token) {
		cdpJsonUrl.searchParams.set("token", token);
	}

	const cdpWebSocketUrl = new URL(`${origin}/ws`);
	cdpWebSocketUrl.protocol = cdpWebSocketUrl.protocol === "https:" ? "wss:" : "ws:";
	cdpWebSocketUrl.searchParams.set("instance", instance);
	if (token) {
		cdpWebSocketUrl.searchParams.set("token", token);
	}

	const wsPath = new URLSearchParams({
		instance,
		...(token ? { token } : {}),
	}).toString();
	const webVncUrl = new URL(`${origin}/vnc.html`);
	webVncUrl.searchParams.set("autoconnect", "1");
	webVncUrl.searchParams.set("resize", "remote");
	webVncUrl.searchParams.set("path", `websockify?${wsPath}`);
	webVncUrl.searchParams.set("instance", instance);
	if (token) {
		webVncUrl.searchParams.set("token", token);
	}

	return {
		webVncUrl: webVncUrl.toString(),
		cdpJsonUrl: cdpJsonUrl.toString(),
		cdpWebSocketUrl: cdpWebSocketUrl.toString(),
		initUrl: initUrl.toString(),
	};
}

function getExpectedAccessToken(env: AppBindings): string | null {
	const token = env.ACCESS_TOKEN?.trim();
	if (!token) {
		return null;
	}
	return token;
}

function getPresentedAccessToken(request: Request): string | null {
	const authHeader = request.headers.get("authorization");
	if (authHeader) {
		const match = authHeader.match(/^Bearer\s+(.+)$/i);
		if (match && match[1]) {
			return match[1].trim();
		}
	}

	const fromQuery = new URL(request.url).searchParams.get("token");
	if (fromQuery) {
		return fromQuery;
	}

	// noVNC may request static assets before auth cookie is persisted.
	// In that race window, fall back to token carried in same-origin Referer query.
	const referer = request.headers.get("referer");
	if (referer) {
		try {
			const requestUrl = new URL(request.url);
			const refererUrl = new URL(referer);
			if (refererUrl.origin === requestUrl.origin) {
				const fromReferer = refererUrl.searchParams.get("token");
				if (fromReferer) {
					return fromReferer;
				}
			}
		} catch {
			// ignore invalid referer
		}
	}

	return readCookie(request, AUTH_COOKIE);
}

async function delay(ms: number): Promise<void> {
	return new Promise((resolve) => setTimeout(resolve, ms));
}

function toLocalCdpRequest(request: Request, pathOverride?: string, options?: { websocket?: boolean }): Request {
	const url = new URL(request.url);
	if (pathOverride !== undefined) {
		url.pathname = pathOverride;
	}

	// Chrome DevTools HTTP/WS rejects non-local Host headers.
	url.protocol = "http:";
	url.hostname = "127.0.0.1";

	const headers = new Headers(request.headers);
	headers.set("host", "127.0.0.1");
	if (!options?.websocket) {
		// Ensure CDP metadata requests are plain HTTP and not treated as WS upgrades.
		headers.delete("connection");
		headers.delete("upgrade");
		headers.delete("sec-websocket-key");
		headers.delete("sec-websocket-version");
		headers.delete("sec-websocket-protocol");
		headers.delete("sec-websocket-extensions");
	}

	return new Request(url.toString(), {
		method: options?.websocket ? request.method : "GET",
		headers,
		body: request.method === "GET" || request.method === "HEAD" ? undefined : request.body,
		redirect: request.redirect,
	});
}

async function startInstance(
	container: DurableObjectStub<MyContainer>,
	options?: {
		proxyUrl?: string;
	},
): Promise<void> {
	const envVars: Record<string, string> = {};
	if (options?.proxyUrl !== undefined) {
		envVars.PROXY_URL = options.proxyUrl;
	}

	await container.startAndWaitForPorts({
		ports: [WEBVNC_PORT, CDP_PORT],
		startOptions: Object.keys(envVars).length > 0 ? { envVars } : undefined,
		cancellationOptions: {
			instanceGetTimeoutMS: CDP_BOOT_TIMEOUT_MS,
			portReadyTimeoutMS: CDP_BOOT_TIMEOUT_MS,
		},
	});
}

async function fetchCdpVersion(container: DurableObjectStub<MyContainer>, request: Request): Promise<Response> {
	try {
		await container.startAndWaitForPorts({
			ports: [CDP_PORT],
			cancellationOptions: {
				instanceGetTimeoutMS: CDP_BOOT_TIMEOUT_MS,
				portReadyTimeoutMS: CDP_BOOT_TIMEOUT_MS,
			},
		});
	} catch (error) {
		console.log("CDP startup wait failed, falling back to direct fetch retries", error);
	}

	const versionReq = toLocalCdpRequest(request, "/json/version");
	for (let attempt = 1; attempt <= CDP_VERSION_RETRIES; attempt++) {
		const versionRes = await container.fetch(switchPort(versionReq, CDP_PORT));
		if (versionRes.ok) {
			return versionRes;
		}

		if (attempt < CDP_VERSION_RETRIES) {
			await delay(CDP_RETRY_DELAY_MS);
		}
	}

	return new Response("Failed to read CDP metadata", { status: 502 });
}

app.use("*", async (c, next) => {
	const pathname = new URL(c.req.url).pathname;
	if (pathname === "/healthz") {
		await next();
		return;
	}

	const expectedToken = getExpectedAccessToken(c.env);
	if (!expectedToken) {
		return new Response("Server access token is not configured.", { status: 503 });
	}

	const presentedToken = getPresentedAccessToken(c.req.raw);
	if (!presentedToken || presentedToken !== expectedToken) {
		if (isNoVncStaticPath(pathname) && hasValidInstanceContext(c.req.raw)) {
			await next();
			return;
		}

		return new Response("Unauthorized", {
			status: 401,
			headers: {
				"WWW-Authenticate": "Bearer",
			},
		});
	}

	c.set("authToken", presentedToken);
	await next();

	if (!isWebSocketUpgrade(c.req.raw)) {
		c.res = withAuthCookie(c.req.raw, c.res, presentedToken);
	}
});

app.get("/api/instances", async (c) => {
	const url = new URL(c.req.url);
	const limit = url.searchParams.get("limit");
	const registryPath = limit ? `/instances?limit=${encodeURIComponent(limit)}` : "/instances";
	const registryRes = await callRegistry(c.env, "GET", registryPath);
	const payload = await parseRegistryJson<{
		ok: boolean;
		items?: ManagedInstanceRecord[];
		count?: number;
	}>(registryRes);
	if (!registryRes.ok || !payload?.ok || !payload.items) {
		return new Response("Failed to list instances.", { status: 502 });
	}

	const items = payload.items.map((item) => ({
		...item,
		endpoints: buildInstanceEndpoints(c.req.raw, item.instance, c.get("authToken")),
	}));

	return Response.json({
		ok: true,
		count: payload.count ?? items.length,
		items,
	});
});

app.post("/api/instances", async (c) => {
	let body: unknown;
	try {
		body = await c.req.raw.json();
	} catch {
		return new Response("Invalid JSON body.", { status: 400 });
	}

	const payload = body as {
		instance?: unknown;
		proxy?: unknown;
		autoStart?: unknown;
	};
	const instance = typeof payload.instance === "string" ? payload.instance.trim() : "";
	if (!INSTANCE_ID_RE.test(instance)) {
		return new Response("Invalid instance parameter.", { status: 400 });
	}

	const proxy = normalizeProxyValue(payload.proxy);
	if (proxy instanceof Response) {
		return proxy;
	}
	const proxyForCreate = proxy ?? null;
	const autoStart = payload.autoStart === undefined ? true : payload.autoStart === true;

	const createRes = await callRegistry(c.env, "POST", "/instances", {
		instance,
		proxy: proxyForCreate,
	});
	if (createRes.status === 409) {
		return new Response("Instance already exists.", { status: 409 });
	}

	const createPayload = await parseRegistryJson<{ ok: boolean; item?: ManagedInstanceRecord }>(createRes);
	if (!createRes.ok || !createPayload?.ok || !createPayload.item) {
		return new Response("Failed to create instance record.", { status: 502 });
	}

	if (autoStart) {
		const container = getContainerByInstance(c.env, instance);
		try {
			await container.destroy().catch(() => {});
			await startInstance(container, { proxyUrl: proxyForCreate ?? undefined });
		} catch (error) {
			await callRegistry(c.env, "DELETE", `/instances/${encodeURIComponent(instance)}`).catch(() => {});
			return new Response(`Failed to start instance: ${String(error)}`, { status: 502 });
		}
	}

	return Response.json(
		{
				ok: true,
				item: createPayload.item,
				started: autoStart,
				endpoints: buildInstanceEndpoints(c.req.raw, instance, c.get("authToken")),
			},
			{ status: 201 },
		);
});

app.get("/api/instances/:instance", async (c) => {
	const instance = c.req.param("instance");
	if (!INSTANCE_ID_RE.test(instance)) {
		return new Response("Invalid instance parameter.", { status: 400 });
	}

	const registryRes = await callRegistry(c.env, "GET", `/instances/${encodeURIComponent(instance)}`);
	if (registryRes.status === 404) {
		return new Response("Instance not found.", { status: 404 });
	}

	const payload = await parseRegistryJson<{ ok: boolean; item?: ManagedInstanceRecord }>(registryRes);
	if (!registryRes.ok || !payload?.ok || !payload.item) {
		return new Response("Failed to query instance.", { status: 502 });
	}

	return Response.json({
		ok: true,
		item: payload.item,
		endpoints: buildInstanceEndpoints(c.req.raw, instance, c.get("authToken")),
	});
});

app.put("/api/instances/:instance", async (c) => {
	const instance = c.req.param("instance");
	if (!INSTANCE_ID_RE.test(instance)) {
		return new Response("Invalid instance parameter.", { status: 400 });
	}

	let body: unknown;
	try {
		body = await c.req.raw.json();
	} catch {
		return new Response("Invalid JSON body.", { status: 400 });
	}

	const payload = body as {
		proxy?: unknown;
		restart?: unknown;
	};
	const proxy = normalizeProxyValue(payload.proxy);
	if (proxy instanceof Response) {
		return proxy;
	}
	const restart = payload.restart === undefined ? true : payload.restart === true;

	const updateRes = await callRegistry(c.env, "PUT", `/instances/${encodeURIComponent(instance)}`, {
		proxy,
		upsert: false,
	});
	if (updateRes.status === 404) {
		return new Response("Instance not found.", { status: 404 });
	}
	const updatePayload = await parseRegistryJson<{ ok: boolean; item?: ManagedInstanceRecord }>(updateRes);
	if (!updateRes.ok || !updatePayload?.ok || !updatePayload.item) {
		return new Response("Failed to update instance record.", { status: 502 });
	}

	if (restart) {
		const container = getContainerByInstance(c.env, instance);
		try {
			await container.destroy().catch(() => {});
			await startInstance(container, { proxyUrl: updatePayload.item.proxy ?? undefined });
		} catch (error) {
			return new Response(`Failed to restart instance: ${String(error)}`, { status: 502 });
		}
	}

	return Response.json({
		ok: true,
		item: updatePayload.item,
		restarted: restart,
		endpoints: buildInstanceEndpoints(c.req.raw, instance, c.get("authToken")),
	});
});

app.delete("/api/instances/:instance", async (c) => {
	const instance = c.req.param("instance");
	if (!INSTANCE_ID_RE.test(instance)) {
		return new Response("Invalid instance parameter.", { status: 400 });
	}

	const deleteRes = await callRegistry(c.env, "DELETE", `/instances/${encodeURIComponent(instance)}`);
	if (deleteRes.status === 404) {
		return new Response("Instance not found.", { status: 404 });
	}
	if (!deleteRes.ok) {
		return new Response("Failed to delete instance record.", { status: 502 });
	}

	await getContainerByInstance(c.env, instance).destroy().catch(() => {});
	return Response.json({
		ok: true,
		deleted: true,
		instance,
	});
});

app.get("/init", async (c) => {
	const instanceRaw = new URL(c.req.url).searchParams.get("instance");
	if (!instanceRaw) {
		return new Response("Missing instance parameter. Use /init?instance=<browser-id>.", { status: 400 });
	}
	if (!INSTANCE_ID_RE.test(instanceRaw)) {
		return new Response("Invalid instance parameter.", { status: 400 });
	}
	const instance = instanceRaw;

	const proxy = getQueryParamRaw(c.req.raw, "proxy");
	if (proxy !== null && proxy.length > 4096) {
		return new Response("Proxy URL is too long.", { status: 400 });
	}

	const container = getContainerByInstance(c.env, instance);
	try {
		await container.destroy().catch(() => {});
		await startInstance(container, { proxyUrl: proxy ?? undefined });
	} catch (error) {
		return new Response(`Failed to start instance: ${String(error)}`, { status: 502 });
	}

	const registryRes = await callRegistry(c.env, "PUT", `/instances/${encodeURIComponent(instance)}`, {
		proxy: proxy ?? null,
		upsert: true,
	});
	if (!registryRes.ok) {
		return new Response("Failed to update instance record.", { status: 502 });
	}

	const versionRes = await fetchCdpVersion(container, c.req.raw);
	if (!versionRes.ok) {
		return versionRes;
	}

	const cdpInfo = (await versionRes.json()) as Record<string, unknown>;
	const wsUrl = new URL(c.req.url);
	wsUrl.protocol = wsUrl.protocol === "https:" ? "wss:" : "ws:";
	wsUrl.pathname = "/ws";
	wsUrl.search = "";
	wsUrl.searchParams.set("instance", instance);
	wsUrl.searchParams.set("token", c.get("authToken"));

	cdpInfo.webSocketDebuggerUrl = wsUrl.toString();
	const endpoints = buildInstanceEndpoints(c.req.raw, instance, c.get("authToken"));

	const payload = {
		ok: true,
		instance,
		proxyEnabled: proxy !== null && proxy.length > 0,
		...endpoints,
		cdp: cdpInfo,
	};

	return withInstanceCookie(c.req.raw, Response.json(payload), instance);
});

app.all("/ws", async (c) => {
	const required = requireInstance(c.req.raw);
	if (required instanceof Response) {
		return required;
	}
	const instance = required;

	const container = getContainerByInstance(c.env, instance);
	const versionRes = await fetchCdpVersion(container, c.req.raw);

	if (!versionRes.ok) {
		return new Response("Failed to read CDP metadata", { status: 502 });
	}

	const cdpInfo = (await versionRes.json()) as Record<string, unknown>;
	const wsUrlRaw = typeof cdpInfo.webSocketDebuggerUrl === "string" ? cdpInfo.webSocketDebuggerUrl : undefined;

	if (!wsUrlRaw) {
		return new Response("CDP websocket endpoint unavailable", { status: 502 });
	}

	const wsUrl = new URL(c.req.url);
	wsUrl.protocol = wsUrl.protocol === "https:" ? "wss:" : "ws:";
	wsUrl.pathname = "/ws";
	wsUrl.search = "";
	wsUrl.searchParams.set("instance", instance);
	wsUrl.searchParams.set("token", c.get("authToken"));
	cdpInfo.webSocketDebuggerUrl = wsUrl.toString();

	if (!isWebSocketUpgrade(c.req.raw)) {
		return withInstanceCookie(c.req.raw, Response.json(cdpInfo), instance);
	}

	const browserWsPath = new URL(wsUrlRaw).pathname;
	const wsReq = toLocalCdpRequest(c.req.raw, browserWsPath, { websocket: true });
	return await container.fetch(switchPort(wsReq, CDP_PORT));
});

app.all("/ws/*", async (c) => {
	const required = requireInstance(c.req.raw);
	if (required instanceof Response) {
		return required;
	}
	const instance = required;

	const container = getContainerByInstance(c.env, instance);
	const cdpReq = toLocalCdpRequest(stripPrefix(c.req.raw, "/ws"), undefined, { websocket: true });
	return await container.fetch(switchPort(cdpReq, CDP_PORT));
});

app.all("*", async (c) => {
	const required = requireInstance(c.req.raw);
	if (required instanceof Response) {
		return required;
	}
	const instance = required;

	const container = getContainerByInstance(c.env, instance);
	const response = await container.fetch(switchPort(c.req.raw, WEBVNC_PORT));
	if (isWebSocketUpgrade(c.req.raw)) {
		return response;
	}
	return withInstanceCookie(c.req.raw, response, instance);
});

export default app;
