import { Container } from "@cloudflare/containers";
import { Hono } from "hono";

export class MyContainer extends Container<Env> {
	defaultPort = 8080;
	sleepAfter = "2m";

	envVars = {
		MODE: "SINGLETON",
	};
}

const app = new Hono<{ Bindings: Env }>();

app.all("/*", async (c) => {
	const singletonId = c.env.MY_CONTAINER.idFromName("singleton-instance");
	const container = c.env.MY_CONTAINER.get(singletonId);
	return await container.fetch(c.req.raw);
});

export default app;