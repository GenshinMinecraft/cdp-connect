import { Container, getContainer } from "@cloudflare/containers";
import { Hono } from "hono";

export class MyContainer extends Container<Env> {
	defaultPort = 8080;
	sleepAfter = "15m";
	enableInternet = true;

	override onStart() {
		console.log("Terminal container started");
	}

	override onStop(params: { exitCode: number; reason: "exit" | "runtime_signal" }) {
		console.log("Terminal container stopped", params);
	}

	override onError(error: unknown) {
		console.log("Terminal container error:", error);
	}
}

const app = new Hono<{
	Bindings: Env;
}>();

const SHARED_TERMINAL_ID = "shared-terminal";

app.get("/healthz", () => new Response("ok"));

app.all("*", async (c) => {
	// Route every HTTP/WebSocket request to the same container instance.
	// This keeps a single Ubuntu environment shared by all connected browsers.
	const container = getContainer(c.env.MY_CONTAINER, SHARED_TERMINAL_ID);
	return await container.fetch(c.req.raw);
});

export default app;
