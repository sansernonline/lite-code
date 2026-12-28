import { describe, expect, it, vi } from "vitest";
import { fakeCore } from "../../core/chat/fake-core";
import { bundledPresets } from "../../core/providers/connections/bundled";
import { runsHere } from "../../core/providers/connections/test-helpers";
import { createConnections } from "./connections-store";

const preset = (id: string) => bundledPresets().find((p) => p.id === id)!;
const ollama = { name: "Ollama", preset: preset("ollama") };

describe("FR-CONN-01_TC-CONN-001_13b_add_test_and_remove", () => {
  it("adds one connection when the button is pressed twice while the test runs", async () => {
    const fake = fakeCore();
    const connections = createConnections(fake.core);

    const [first, second] = await Promise.all([connections.add(ollama), connections.add(ollama)]);

    expect(first?.ok).toBe(true);
    expect(second).toBeNull();
    expect(fake.named("connection_add")).toHaveLength(1);
    expect(connections.store.get().isAdding).toBe(false);
  });

  it("gives the key to connection_set_secret only and keeps just the hint", async () => {
    const fake = fakeCore();
    const connections = createConnections(fake.core);
    const secret = "test-key-abcdefgh9876";

    await connections.add({ name: "ของฉัน", preset: preset("openai"), secret });

    const carried = fake.calls.filter(([, args]) => JSON.stringify(args).includes(secret)).map(([name]) => name);
    expect(carried).toEqual(["connection_set_secret"]);
    expect(JSON.stringify(connections.store.get())).not.toContain(secret);
    expect(connections.store.get().items[0].secretHint).toBe("…9876");
  });

  it("loads the existing connections at start and finds their models", async () => {
    const fake = fakeCore();
    await createConnections(fake.core).add(ollama);

    const reopened = createConnections(fake.core);
    await reopened.load();

    await vi.waitFor(() =>
      expect(reopened.store.get().models["conn-1"]).toEqual({ status: "ready", list: runsHere("llama3") }),
    );
  });

  it("marks a failed discovery and succeeds on retry", async () => {
    const fake = fakeCore();
    const connections = createConnections(fake.core);
    await connections.add(ollama);
    fake.provider.status = 500;

    await connections.discover("conn-1");
    expect(connections.store.get().models["conn-1"]).toEqual({ status: "failed" });

    fake.provider.status = 200;
    await connections.discover("conn-1");
    expect(connections.store.get().models["conn-1"]?.status).toBe("ready");
  });

  it.each([
    ["duplicate_name", "ชื่อนี้ถูกใช้แล้ว"],
    ["invalid_base_url", "https://"],
    ["refused_by_user", "ตอบ Yes"],
  ])("says in Thai what to do after %s", async (code, words) => {
    const fake = fakeCore();
    fake.fail.connection_add = code;

    const result = await createConnections(fake.core).add(ollama);

    expect(result).toMatchObject({ ok: false, message: expect.stringContaining(words) });
  });

  it.each([
    [401, "กุญแจ"],
    [500, "ตรวจที่อยู่ปลายทาง"],
  ])("removes the record and explains when the test answers %i", async (status, words) => {
    const fake = fakeCore();
    fake.provider.status = status;

    const result = await createConnections(fake.core).add(ollama);

    expect(result).toMatchObject({ ok: false, message: expect.stringContaining(words) });
    expect(fake.connections).toHaveLength(0);
  });

  it("removes a connection and reports a test of a stored one", async () => {
    const fake = fakeCore();
    const connections = createConnections(fake.core);
    await connections.add(ollama);

    expect(await connections.retest("conn-1")).toMatchObject({ isOk: true });
    await connections.remove("conn-1");

    expect(connections.store.get().items).toEqual([]);
    expect(fake.named("connection_remove")).toEqual([{ connectionId: "conn-1" }]);
  });
});

describe("FR-CONN-01_13b_cancel_and_messages", () => {
  const openai = { name: "ของฉัน", preset: preset("openai"), secret: "test-key-abcdefgh9876" };

  it("keeps nothing, key included, when cancelled while testing", async () => {
    const fake = fakeCore();
    fake.provider.isListHeld = true;
    const connections = createConnections(fake.core);
    const adding = connections.add(openai);
    await vi.waitFor(() => expect(fake.named("provider_request")).toHaveLength(1));

    connections.cancelAdd();

    await expect(adding).resolves.toMatchObject({ ok: false });
    expect(fake.connections).toEqual([]);
    expect(fake.named("connection_remove")).toHaveLength(1);
    expect(fake.named("connection_confirm")).toHaveLength(0);
    expect(connections.store.get()).toMatchObject({ items: [], isAdding: false });
  });

  it.each([
    ["connection_set_secret", true],
    ["connection_confirm", false],
  ])("blames the key only when %s failed", async (command, isAboutKey) => {
    const fake = fakeCore();
    fake.fail[command] = "db_failed";

    const result = await createConnections(fake.core).add(openai);

    expect(result).toMatchObject({ ok: false });
    expect(result && !result.ok && result.message.includes("กุญแจ")).toBe(isAboutKey);
  });

  it.each([
    ["refused_by_user", "ทดสอบและบันทึก"],
    ["invalid_base_url", "Ollama หรือ LM Studio"],
  ])("explains %s with what is on the screen", async (code, words) => {
    const fake = fakeCore();
    fake.fail.connection_add = code;

    const result = await createConnections(fake.core).add(openai);

    expect(result && !result.ok && result.message).toContain(words);
  });
});
