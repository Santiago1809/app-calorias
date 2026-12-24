import { handleRequest } from "./logic.ts";

Deno.serve((req) =>
  handleRequest(req, {
    env: Deno.env.toObject(),
    fetch: (input, init) => fetch(input, init),
  })
);
