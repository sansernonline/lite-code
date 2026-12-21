// Starts the free QA provider (Ollama in Docker, D124), pulls a small model, then runs tests/live with its URL set.
// Usage: npm run test:live  ·  env OLLAMA_QA_PORT (11434) · LITE_CODE_OLLAMA_MODEL (qwen2.5:0.5b, about 400 MB)
import { execFileSync, spawnSync } from "node:child_process";

const NAME = "lite-code-ollama-qa";
const PORT = process.env.OLLAMA_QA_PORT ?? "11434";
const MODEL = process.env.LITE_CODE_OLLAMA_MODEL ?? "qwen2.5:0.5b";
const URL = `http://localhost:${PORT}`;

const docker = (...args) => execFileSync("docker", args, { encoding: "utf8" }).trim();

function ensureContainer() {
  const state = spawnSync("docker", ["inspect", "-f", "{{.State.Running}}", NAME], { encoding: "utf8" });
  if (state.status !== 0) {
    docker(
      "run",
      "-d",
      "--name",
      NAME,
      "-p",
      `127.0.0.1:${PORT}:11434`,
      "-v",
      `${NAME}-models:/root/.ollama`,
      "--memory",
      "2g",
      "ollama/ollama:latest",
    );
  } else if (state.stdout.trim() !== "true") {
    docker("start", NAME);
  }
}

async function waitReady() {
  for (let i = 0; i < 30; i++) {
    const ok = await fetch(`${URL}/api/version`).then(
      (r) => r.ok,
      () => false,
    );
    if (ok) return;
    await new Promise((r) => setTimeout(r, 1000));
  }
  throw new Error(`${NAME} did not answer on ${URL} within 30 s; run: docker logs ${NAME}`);
}

ensureContainer();
await waitReady();
docker("exec", NAME, "ollama", "pull", MODEL);
const run = spawnSync("npx", ["vitest", "run", "tests/live"], {
  stdio: "inherit",
  shell: process.platform === "win32",
  env: { ...process.env, LITE_CODE_OLLAMA_URL: URL, LITE_CODE_OLLAMA_MODEL: MODEL },
});
process.exit(run.status ?? 1);
